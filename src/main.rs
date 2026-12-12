use aether::{compile, ir, project, syntax, vm};
use std::{
    env, fs,
    io::{self, BufRead, Write},
    time::Instant,
};

const FUEL: u64 = 100_000_000;
fn repl() -> io::Result<()> {
    // Each line is a separate entry program.
    while let Some(line) = {
        print!("ae> ");
        io::stdout().flush()?;
        io::stdin().lock().lines().next().transpose()?
    } {
        if line.trim() == ":quit" {
            break;
        }
        let line = if line.trim_end().ends_with(';') || line.trim_end().ends_with('}') {
            line
        } else {
            format!("print({line});")
        };
        match aether::run(&line, true, FUEL) {
            Ok(out) => {
                for line in out {
                    println!("{line}");
                }
            }
            Err(error) => eprintln!("{}", error.diagnostic(&line)),
        }
    }
    Ok(())
}
fn main() -> std::process::ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    match cli(&args) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            std::process::ExitCode::FAILURE
        }
    }
}
fn cli(args: &[String]) -> std::result::Result<(), Box<dyn std::error::Error>> {
    let Some(command) = args.first().map(String::as_str) else {
        usage();
        return Ok(());
    };
    if command == "--version" {
        println!("aether {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    if command == "--help" {
        usage();
        return Ok(());
    }
    if command == "repl" && args.len() == 1 {
        repl()?;
        return Ok(());
    }
    if command == "pkg" {
        println!("{}", project::packages(&args[1..], &env::current_dir()?)?);
        return Ok(());
    }
    let path = args.get(1).ok_or("Missing source path")?;
    let mut optimize = true;
    let mut trace = false;
    let mut fuel = FUEL;
    let mut repeats = 5;
    let mut output = None;
    let mut solver = String::from("z3");
    let mut source_path = None;
    let mut options = args[2..].iter();
    while let Some(option) = options.next() {
        match option.as_str() {
            "--no-opt" => optimize = false,
            "--trace" => trace = true,
            "--fuel" => fuel = options.next().ok_or("Missing fuel value")?.parse::<u64>()?,
            "--repeats" => {
                repeats = options
                    .next()
                    .ok_or("Missing repetitions")?
                    .parse::<usize>()?
                    .clamp(1, 100)
            }
            "-o" => output = Some(options.next().ok_or("Missing output path")?),
            "--solver" => solver = options.next().ok_or("Missing solver path")?.clone(),
            "--source-path" if command == "check" => {
                source_path = Some(options.next().ok_or("Missing source origin")?.clone())
            }
            other => return Err(format!("Unknown option {other}").into()),
        }
    }
    let loaded = project::load(
        std::path::Path::new(path),
        source_path.as_deref().map(std::path::Path::new),
    )?;
    let source = &loaded.text;
    let pretty = |error: aether::Error| loaded.diagnostic(error);
    match command {
        "lex" => println!("{:#?}", syntax::lex(&source).map_err(pretty)?),
        "ast" => println!("{:#?}", syntax::parse(&source).map_err(pretty)?),
        "verify" => {
            use aether::contracts::Outcome::*;
            let reports = aether::contracts::verify(&source, &solver).map_err(pretty)?;
            if reports.is_empty() {
                println!("No postconditions to verify");
            }
            for (name, result) in reports {
                match result {
                    Proven => println!("{name}: Proven"),
                    Disproven(model) => println!("{name}: Disproven\n{model}"),
                    Unknown(reason) => println!("{name}: Unknown ({reason})"),
                }
            }
        }
        _ => {
            let start = Instant::now();
            let program = compile(&source, optimize).map_err(pretty)?;
            let compile_ns = start.elapsed().as_nanos();
            match command {
                "check" => println!("OK"),
                "emit-ir" | "disassemble" => print!("{}", ir::dump(&program)),
                "emit-cfg" => print!("{}", ir::cfg(&program)),
                "emit-native" => print!("{}", aether::native::emit(&program).map_err(pretty)?),
                "build" => {
                    let code = aether::native::emit(&program).map_err(pretty)?;
                    let out = output.ok_or("Specify a native executable output with -o PATH")?;
                    let target = std::path::Path::new(out);
                    if target.exists() {
                        return Err("Native output already exists; choose an unused path".into());
                    }
                    let generated = target.with_extension("aether.rs");
                    if generated.exists() {
                        return Err("Generated source path already exists".into());
                    }
                    let mut file = fs::OpenOptions::new()
                        .create_new(true)
                        .write(true)
                        .open(&generated)?;
                    file.write_all(code.as_bytes())?;
                    drop(file);
                    let status = std::process::Command::new("rustc")
                        .arg(&generated)
                        .args([
                            "--crate-name",
                            "aether_generated",
                            "--edition=2021",
                            "-C",
                            "opt-level=3",
                            "-o",
                            out,
                        ])
                        .status()?;
                    if !status.success() {
                        return Err("rustc failed to emit the native executable".into());
                    }
                }
                "run" => {
                    let result = vm::execute(&program, fuel, trace).map_err(pretty)?;
                    for line in result.trace {
                        eprintln!("{line}");
                    }
                    for line in result.output {
                        println!("{line}");
                    }
                }
                "bench" => {
                    let (steps, mut times) =
                        vm::benchmark(&program, fuel, repeats).map_err(pretty)?;
                    let raw = format!("{times:?}");
                    times.sort_unstable();
                    println!("{{\"compile_ns\":{compile_ns},\"median_run_ns\":{},\"run_ns\":{raw},\"steps\":{steps},\"optimized\":{optimize}}}",times[times.len()/2]);
                }
                _ => return Err("Unknown command. Run aether --help.".into()),
            }
        }
    }
    Ok(())
}
fn usage() {
    println!("aether <run|check|lex|ast|emit-ir|emit-cfg|disassemble|bench|emit-native> FILE [--no-opt] [--trace] [--fuel N] [--repeats N]\naether build FILE -o PATH\naether verify FILE [--solver PATH]\naether pkg <init|add NAME FILE|list|remove NAME>\naether repl");
}
