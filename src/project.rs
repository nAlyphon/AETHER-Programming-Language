//! File modules and self-contained, local package installation.
use crate::{
    syntax::{self, Span, Token},
    Error,
};
use std::{
    collections::HashSet,
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    path::{Path, PathBuf},
};

const LIMIT: usize = 512_000;
const MANIFEST: &str = "Aether.toml";
const PACKAGES: &str = ".aether/packages";
fn invalid(s: impl Into<String>) -> io::Error {
    io::Error::other(s.into())
}
fn read(path: &Path) -> io::Result<String> {
    let mut source = String::new();
    File::open(path)?
        .take((LIMIT + 1) as u64)
        .read_to_string(&mut source)?;
    if source.len() > LIMIT {
        return Err(invalid("Source size limit exceeded"));
    }
    Ok(source)
}
fn canonical_parent(path: &Path) -> io::Result<PathBuf> {
    let path = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()?.join(path)
    };
    if path.exists() {
        return path.canonicalize();
    }
    let name = path
        .file_name()
        .ok_or_else(|| invalid("Missing source filename"))?;
    Ok(path
        .parent()
        .ok_or_else(|| invalid("Missing source directory"))?
        .canonicalize()?
        .join(name))
}
fn root_of(dir: &Path) -> PathBuf {
    dir.ancestors()
        .find(|p| p.join(MANIFEST).is_file())
        .unwrap_or(dir)
        .to_path_buf()
}
fn package_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}
fn package_path(root: &Path, name: &str) -> io::Result<PathBuf> {
    if !package_name(name) {
        return Err(invalid(
            "Invalid package name; use ASCII letters, digits, hyphen or underscore",
        ));
    }
    if !root.join(MANIFEST).is_file() {
        return Err(invalid(
            "No Aether.toml project; run aether pkg init in your project directory",
        ));
    }
    Ok(root.join(PACKAGES).join(format!("{name}.ae")))
}
fn imports(text: &str) -> crate::Result<(String, Vec<(String, Span)>)> {
    let tokens = syntax::lex(text)?;
    let mut i = 0;
    let mut masked = text.as_bytes().to_vec();
    let mut requests = vec![];
    while matches!(tokens.get(i).map(|t|&t.0),Some(Token::Word(name)) if name=="import") {
        let start = tokens[i].1 .0;
        match (tokens.get(i + 1), tokens.get(i + 2)) {
            (
                Some(syntax::Lexeme(Token::Text(path), _)),
                Some(syntax::Lexeme(Token::Symbol(";"), end)),
            ) => {
                let span = Span(start, end.1);
                for b in &mut masked[span.0..span.1] {
                    if *b != b'\n' && *b != b'\r' {
                        *b = b' ';
                    }
                }
                requests.push((path.clone(), span));
                i += 3;
            }
            _ => {
                return Err(Error::new(
                    tokens[i].1,
                    "Use import \"relative/path.ae\"; or import \"pkg:name\"; before declarations",
                ))
            }
        }
    }
    Ok((
        String::from_utf8(masked).expect("masked source is UTF-8"),
        requests,
    ))
}
#[derive(Debug)]
struct Segment {
    path: PathBuf,
    original: String,
    offset: usize,
}
#[derive(Debug)]
pub struct Source {
    pub text: String,
    segments: Vec<Segment>,
}
impl Source {
    pub fn diagnostic(&self, e: Error) -> String {
        let index = self
            .segments
            .iter()
            .rposition(|part| part.offset <= e.span.0)
            .unwrap_or(0);
        let part = &self.segments[index];
        let start = e
            .span
            .0
            .saturating_sub(part.offset)
            .min(part.original.len());
        let end = e
            .span
            .1
            .saturating_sub(part.offset)
            .min(part.original.len());
        let local = Error::new(Span(start, end), e.message).diagnostic(&part.original);
        if index == 0 {
            local
        } else {
            format!("{}:{local}", part.path.display())
        }
    }
}
struct Loader {
    source: Source,
    root: PathBuf,
    active: HashSet<PathBuf>,
    seen: HashSet<PathBuf>,
}
impl Loader {
    fn resolve(&self, dir: &Path, request: &str) -> io::Result<PathBuf> {
        let target = if let Some(package) = request.strip_prefix("pkg:") {
            package_path(&self.root, package)?
        } else {
            let p = Path::new(request);
            if p.is_absolute() || p.extension().and_then(|s| s.to_str()) != Some("ae") {
                return Err(invalid(
                    "Module imports must be relative .ae paths or pkg:name",
                ));
            }
            dir.join(p)
        };
        let path = target
            .canonicalize()
            .map_err(|e| invalid(format!("Cannot resolve import '{request}': {e}")))?;
        if !path.starts_with(&self.root) || !path.is_file() {
            return Err(invalid(
                "Imported module must be a file inside the project root",
            ));
        }
        Ok(path)
    }
    fn visit(&mut self, path: PathBuf, text: String, entry: bool) -> io::Result<()> {
        if !self.active.insert(path.clone()) {
            return Err(invalid(format!("Cyclic module import: {}", path.display())));
        }
        if self.active.len() > 32 || self.seen.len() >= 128 {
            return Err(invalid("Module depth or count limit exceeded"));
        }
        self.seen.insert(path.clone());
        let report = |err: Error| {
            let message = err.diagnostic(&text);
            invalid(if entry {
                message
            } else {
                format!("{}:{message}", path.display())
            })
        };
        let (masked, requests) = imports(&text).map_err(report)?;
        if !entry {
            let ast = syntax::parse(&masked).map_err(report)?;
            if let Some(stmt) = ast.entry.first() {
                return Err(report(Error::new(
                    stmt.1,
                    "Imported modules may only declare functions and models",
                )));
            }
        }
        if self.source.text.len() + masked.len() + 1 > LIMIT {
            return Err(invalid("Combined source size limit exceeded"));
        }
        let offset = self.source.text.len();
        self.source.text.push_str(&masked);
        self.source.text.push('\n');
        self.source.segments.push(Segment {
            path: path.clone(),
            original: text.clone(),
            offset,
        });
        for (request, span) in &requests {
            let target = self
                .resolve(path.parent().unwrap(), request)
                .map_err(|e| report(Error::new(*span, e.to_string())))?;
            if self.active.contains(&target) {
                return Err(report(Error::new(
                    *span,
                    format!("Cyclic module import: {}", target.display()),
                )));
            }
            if !self.seen.contains(&target) {
                let module = read(&target).map_err(|e| report(Error::new(*span, e.to_string())))?;
                self.visit(target, module, false)?;
            }
        }
        self.active.remove(&path);
        Ok(())
    }
}
pub fn load(path: &Path, origin: Option<&Path>) -> io::Result<Source> {
    let location = canonical_parent(origin.unwrap_or(path))?;
    let dir = location
        .parent()
        .ok_or_else(|| invalid("Missing project directory"))?;
    let root = root_of(dir);
    let mut loader = Loader {
        source: Source {
            text: String::new(),
            segments: vec![],
        },
        root,
        active: HashSet::new(),
        seen: HashSet::new(),
    };
    loader.visit(location, read(path)?, true)?;
    Ok(loader.source)
}
fn package_dir(root: &Path, create: bool) -> io::Result<PathBuf> {
    let dir = root.join(PACKAGES);
    if create {
        let parent = root.join(".aether");
        if parent.exists() && !parent.canonicalize()?.starts_with(root) {
            return Err(invalid("Package directory must remain inside the project"));
        }
        if dir.exists() && !dir.canonicalize()?.starts_with(root) {
            return Err(invalid("Package directory must remain inside the project"));
        }
        fs::create_dir_all(&dir)?;
    }
    let actual = dir.canonicalize()?;
    if !actual.starts_with(root) || !actual.is_dir() {
        return Err(invalid("Package directory must remain inside the project"));
    }
    Ok(actual)
}
pub fn packages(args: &[String], cwd: &Path) -> io::Result<String> {
    let cwd = cwd.canonicalize()?;
    match args {
        [cmd] if cmd == "init" => {
            let path = cwd.join(MANIFEST);
            let mut file = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path)?;
            file.write_all(b"[package]\nname = \"aether-project\"\nversion = \"0.1.0\"\n")?;
            Ok(format!("Created {}", path.display()))
        }
        [cmd, name, source] if cmd == "add" => {
            let root = root_of(&cwd);
            let _ = package_path(&root, name)?;
            let text = read(Path::new(source))?;
            let (masked, requests) = imports(&text).map_err(|e| invalid(e.diagnostic(&text)))?;
            if requests.iter().any(|(path, _)| !path.starts_with("pkg:")) {
                return Err(invalid("Local packages must be single .ae modules; their dependencies may use pkg:name imports"));
            }
            let ast = syntax::parse(&masked).map_err(|e| invalid(e.diagnostic(&text)))?;
            if !ast.entry.is_empty() {
                return Err(invalid("Packages may only declare functions and models"));
            }
            let dir = package_dir(&root, true)?;
            let target = dir.join(format!("{name}.ae"));
            let mut file = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(target)?;
            file.write_all(text.as_bytes())?;
            Ok(format!("Installed {name}"))
        }
        [cmd] if cmd == "list" => {
            let root = root_of(&cwd);
            if !root.join(MANIFEST).is_file() {
                return Err(invalid("No Aether.toml project"));
            }
            if !root.join(PACKAGES).exists() {
                return Ok("No local packages".into());
            }
            let mut names = vec![];
            for entry in fs::read_dir(package_dir(&root, false)?)? {
                let entry = entry?;
                let path = entry.path();
                if entry.file_type()?.is_file()
                    && path.extension().and_then(|e| e.to_str()) == Some("ae")
                {
                    if let Some(name) = path.file_stem().and_then(|s| s.to_str()) {
                        names.push(name.to_owned());
                    }
                }
            }
            names.sort();
            Ok(if names.is_empty() {
                "No local packages".into()
            } else {
                names.join("\n")
            })
        }
        [cmd, name] if cmd == "remove" => {
            let root = root_of(&cwd);
            let _ = package_path(&root, name)?;
            let dir = package_dir(&root, false)?;
            fs::remove_file(dir.join(format!("{name}.ae")))?;
            Ok(format!("Removed {name}"))
        }
        _ => Err(invalid(
            "Usage: aether pkg init | add NAME FILE | list | remove NAME",
        )),
    }
}
