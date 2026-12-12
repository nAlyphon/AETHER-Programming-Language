use aether::{compile, project, run};
use std::{
    fs,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
struct Dir(PathBuf);
impl Dir {
    fn new() -> Self {
        let p = std::env::temp_dir().join(format!(
            "aether-project-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&p).unwrap();
        Self(p)
    }
    fn write(&self, name: &str, text: &str) -> PathBuf {
        let p = self.0.join(name);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(&p, text).unwrap();
        p
    }
    fn pkg(&self, args: &[&str]) -> std::io::Result<String> {
        project::packages(
            &args.iter().map(|a| a.to_string()).collect::<Vec<_>>(),
            &self.0,
        )
    }
    fn output(&self, path: &Path) -> Vec<String> {
        let s = project::load(path, None).unwrap();
        run(&s.text, true, 100_000).unwrap()
    }
}
impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
#[test]
fn module_resolution_duplicate_imports_and_source_locations() {
    let d = Dir::new();
    d.write("lib/f.ae", "fn twice(x: Int)->Int{return x*2;}");
    d.write(
        "lib/g.ae",
        "import \"f.ae\"; fn thrice(x:Int)->Int{return twice(x)+x;}",
    );
    let main = d.write(
        "main.ae",
        "import \"lib/f.ae\";\nimport \"lib/g.ae\";\nprint(thrice(7));",
    );
    assert_eq!(d.output(&main), ["21"]);
    let buffer = d.write("buffer/change.ae", "import \"lib/f.ae\";\nprint(twice(6));");
    let loaded = project::load(&buffer, Some(&main)).unwrap();
    assert_eq!(run(&loaded.text, true, 100_000).unwrap(), ["12"]);
    d.write("lib/f.ae", "fn twice(x:Int)->Int {return true;}");
    let loaded = project::load(&main, None).unwrap();
    let err = compile(&loaded.text, true).unwrap_err();
    assert!(loaded.diagnostic(err).contains("f.ae:1:"));
}
#[test]
fn local_package_lifecycle() {
    let d = Dir::new();
    d.pkg(&["init"]).unwrap();
    assert!(d.pkg(&["init"]).is_err());
    let library = d.write(
        "stats.ae",
        "fn mean2(x:Float,y:Float)->Float{return (x+y)/2.0;}",
    );
    d.pkg(&["add", "stats", library.to_str().unwrap()]).unwrap();
    assert_eq!(d.pkg(&["list"]).unwrap(), "stats");
    assert!(d.pkg(&["add", "stats", library.to_str().unwrap()]).is_err());
    let main = d.write(
        "src/main.ae",
        "import \"pkg:stats\"; print(mean2(2.0,6.0));",
    );
    assert_eq!(d.output(&main), ["4"]);
    d.pkg(&["remove", "stats"]).unwrap();
    assert!(project::load(&main, None).is_err());
    assert_eq!(d.pkg(&["list"]).unwrap(), "No local packages");
}
#[test]
fn rejects_cycles_entry_side_effects_and_escapes() {
    let d = Dir::new();
    let outer = Dir::new();
    let a = d.write("a.ae", "import \"b.ae\";");
    d.write("b.ae", "import \"a.ae\";");
    assert!(project::load(&a, None)
        .unwrap_err()
        .to_string()
        .contains("Cyclic"));
    d.write("b.ae", "print(2);");
    assert!(project::load(&a, None)
        .unwrap_err()
        .to_string()
        .contains("only declare"));
    let target = outer.write("outside.ae", "fn f()->Int{return 1;}");
    let absolute = target.to_string_lossy().replace('\\', "/");
    let escape = d.write("escape.ae", &format!("import \"{absolute}\";"));
    assert!(project::load(&escape, None).is_err());
}
