use aether::{
    compile,
    ir::{self, Inst},
    run,
    syntax::{lex, Token},
    vm,
};
const FUEL: u64 = 100_000_000;

#[test]
fn lexer_locations_and_unicode_strings() {
    let result = lex("// note\nlet x = \"λ\";").unwrap();
    assert_eq!(result[0].1 .0, 8);
    assert_eq!(result[3].0, Token::Text("λ".into()));
    assert!(lex("1__0").is_err());
    assert!(lex("\"\\q\"").is_err());
}
#[test]
fn arithmetic_scope_function_and_control() {
    assert_eq!(run("fn f(n: Int)->Int { if n<2 {return 1;} return n*f(n-1); } print(f(10)); print(-2^3^2);",true,FUEL).unwrap(),
        ["3628800","-512"]);
    assert_eq!(
        run(
            "var i=0; var x=1; while i<5 {let step=2; x=x*step; i=i+1;} print(x);",
            true,
            FUEL
        )
        .unwrap(),
        ["32"]
    );
    assert_eq!(
        run(
            "let x=2; if true {let x=3; print(x);} print(x);",
            true,
            FUEL
        )
        .unwrap(),
        ["3", "2"]
    );
    assert_eq!(
        run(
            "print(false && (1 / 0 == 1));print(true || (1 / 0 == 1));",
            true,
            FUEL
        )
        .unwrap(),
        ["false", "true"]
    );
}
#[test]
fn type_effect_and_runtime_rejections() {
    for bad in [
        "let x: Float=2;",
        "let x=2; x=3;",
        "fn f()->Int { print(2); return 1; }",
        "model m()->Float { return 2.0; } print(m());",
        "fn f()->Float { let x ~ Normal(0.0,1.0); return x; }",
        "print([1, 2.0]);",
        "fn f(x: Int)->Int {if x>0 {return x;}}",
    ] {
        assert!(compile(bad, true).is_err(), "{bad}");
    }
    for bad in [
        "print(9223372036854775807+1);",
        "print(sqrt(-1.0));",
        "print(at([2],2));",
        "print(Normal(0.0,-1.0));",
        "fn f(x:Int)->Int requires x>0 {return x;} print(f(0));",
        "fn f(x:Int)->Int ensures result > x {let x=0; return x;} print(f(4));",
    ] {
        assert!(run(bad, true, FUEL).is_err(), "{bad}");
    }
    assert!(run("while true {}", true, 40)
        .unwrap_err()
        .message
        .contains("budget"));
}
#[test]
fn typed_ir_verifier_rejects_bad_edges_and_stack() {
    let mut broken = compile("print(2);", false).unwrap();
    let entry = broken.entry;
    broken.functions[entry].code[0].0 = Inst::Jump(999);
    assert!(ir::verify(&broken).is_err());
    broken.functions[entry].code[0].0 = Inst::Drop;
    assert!(ir::verify(&broken).is_err());
}
#[test]
fn differential_optimization_and_traps() {
    for i in -30..30 {
        let src = format!("let x={i}; print(x+(12*7) - 6^2); print((3.0*4.0)+0.25);");
        assert_eq!(
            run(&src, true, FUEL).unwrap(),
            run(&src, false, FUEL).unwrap()
        );
    }
    let src = "print(1/0);";
    assert_eq!(
        run(src, true, FUEL).unwrap_err().span,
        run(src, false, FUEL).unwrap_err().span
    );
    let p = compile("print(2*3);", true).unwrap();
    assert!(ir::dump(&p).contains("Nop"));
    assert!(!vm::execute(&p, FUEL, true).unwrap().trace.is_empty());
}
#[test]
fn analytical_gradient_and_cdf() {
    let results = run(include_str!("../examples/gradient.ae"), true, FUEL).unwrap();
    assert!((results[0].parse::<f64>().unwrap() - (12.0 + 2.0_f64.cos())).abs() < 1e-12);
    assert_eq!(results[1], "32");
    let result = run("print(cdf(Normal(0.0,1.0),1.96));", true, FUEL).unwrap();
    assert!((result[0].parse::<f64>().unwrap() - 0.97500210485).abs() < 2e-7);
}
#[test]
fn seeded_sampling_reuse_is_not_independence() {
    let src = "model shared()->Float {let x~Normal(0.0,1.0);return x-x;}
        model separate()->Float {let x~Normal(0.0,1.0);let y~Normal(0.0,1.0);return x-y;}
        let a=infer shared() using MonteCarlo {samples:20000,seed:42};
        let b=infer separate() using MonteCarlo {samples:20000,seed:42};
        print(variance(a)); print(variance(b));";
    let out = run(src, true, FUEL).unwrap();
    assert_eq!(out, run(src, false, FUEL).unwrap());
    assert_eq!(out[0], "0");
    assert!((out[1].parse::<f64>().unwrap() - 2.0).abs() < 0.1);
}
#[test]
fn bounded_syntax_noise_does_not_panic() {
    let pieces = [
        "let ", "var ", "if ", "fn ", "x", "(", ")", "{", "}", "[", "]", "1", "+", ";", "λ",
    ];
    let mut state = 12345678_u64;
    for n in 1..900 {
        let mut sample = String::new();
        for _ in 0..n % 45 {
            state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
            sample.push_str(pieces[(state >> 32) as usize % pieces.len()]);
        }
        let _ = compile(&sample, true);
    }
}
