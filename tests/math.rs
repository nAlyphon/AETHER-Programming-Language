use aether::{
    compile,
    ir::{self, Higher, Inst},
    run,
};
const FUEL: u64 = 100_000_000;
fn outputs(src: &str) -> Vec<String> {
    let result = run(src, true, FUEL).unwrap();
    assert_eq!(result, run(src, false, FUEL).unwrap());
    result
}
#[test]
fn matrix_and_vector_algebra() {
    let result = outputs(
        r#"
let a: Matrix = [[1.0,2.0],[3.0,4.0]];
let b: Matrix = [[2.0,0.0],[1.0,2.0]];
let v: Vector = [3.0,4.0];
print(vec_add(v,[1.0,2.0]));
print(scale(2.0,v)); print(norm(v)); print(transpose(a));
print(matmul(a,b)); print(matvec(a,v));
print(solve([[3.0,1.0],[1.0,2.0]],[9.0,8.0]));
print(solve([[0.0,1.0],[2.0,3.0]],[1.0,5.0]));
"#,
    );
    assert_eq!(
        result,
        [
            "[4, 6]",
            "[6, 8]",
            "5",
            "[[1, 3], [2, 4]]",
            "[[4, 4], [10, 8]]",
            "[11, 25]",
            "[2, 3]",
            "[1, 1]"
        ]
    );
}
#[test]
fn symbolic_polynomial_roundtrip() {
    let result = outputs(
        r#"
print(sym_simplify("(x+1)*(x-1)+2*x","x"));
let d=sym_diff("x^3+2*x-5","x");print(d);
print(sym_eval(d,"x",2.0));
print(sym_diff("7","t"));
"#,
    );
    assert_eq!(result, ["x^2 + 2.0*x - 1.0", "3.0*x^2 + 2.0", "14", "0.0"]);
}
#[test]
fn numerical_ode_and_optimization() {
    let result = outputs(
        r#"
fn decay(t: Float,y: Float)->Float {return -y;}
fn objective(x: Float)->Float {return (x-3.0)^2.0;}
print(rk4(decay,0.0,1.0,1.0,100));
print(minimize(objective,-10.0,10.0,80));
"#,
    );
    assert!((result[0].parse::<f64>().unwrap() - (-1.0_f64).exp()).abs() < 1e-9);
    assert!((result[1].parse::<f64>().unwrap() - 3.0).abs() < 1e-7);
    let a = outputs("fn f(t:Float,y:Float)->Float{return t;} print(rk4(f,2.0,5.0,0.0,10));");
    assert!((a[0].parse::<f64>().unwrap() - 3.0).abs() < 1e-12);
}
#[test]
fn parallel_mapping_preserves_order_and_values() {
    let result = outputs(
        r#"
fn f(x:Float)->Float{return x*x;}
print(par_map(f,[1.0,-2.0,3.0,4.0,5.0],1));
print(par_map(f,[1.0,-2.0,3.0,4.0,5.0],4));
"#,
    );
    assert_eq!(result, ["[1, 4, 9, 16, 25]", "[1, 4, 9, 16, 25]"]);
}
#[test]
fn bounds_types_domains_and_fuel() {
    for bad in [
        "print(matmul([[1.0,2.0]],[[1.0,2.0]]));",
        "print(transpose([[1.0,2.0],[3.0]]));",
        "print(solve([[1.0,2.0],[2.0,4.0]],[3.0,6.0]));",
        "print(vec_add([1.0],[1.0,2.0]));",
        "print(sym_diff(\"x^33\",\"x\"));",
        "print(sym_eval(\"sin(x)\",\"x\",1.0));",
        "print(sym_simplify(\"x/(x+1)\",\"x\"));",
        "fn f(x:Int)->Float{return Float(x);}print(par_map(f,[1.0],2));",
        "model f(x:Float)->Float{return x;}print(par_map(f,[1.0],2));",
        "fn f(x:Float)->Float{return x;}print(par_map(f,[1.0,2.0],17));",
        "fn f(x:Float)->Float{return 1.0/x;}print(par_map(f,[1.0,0.0],2));",
        "fn f(x:Float)->Float{return x;}print(minimize(f,1.0,0.0,5));",
        "fn f(t:Float,y:Float)->Float{return y;}print(rk4(f,0.0,1.0,1.0,0));",
    ] {
        assert!(run(bad, true, FUEL).is_err(), "{bad}");
    }
    assert!(run(
        "fn f(x:Float)->Float {while true{} return x;} print(par_map(f,[1.0,2.0],2));",
        true,
        1000
    )
    .unwrap_err()
    .message
    .contains("budget"));
    let mut ir = compile(
        "fn f(x:Float)->Float{return x;} print(par_map(f,[1.0],2));",
        false,
    )
    .unwrap();
    let instruction = ir.functions[ir.entry]
        .code
        .iter_mut()
        .find(|(inst, _)| matches!(inst, Inst::Higher(..)))
        .unwrap();
    instruction.0 = Inst::Higher(Higher::Rk4, 0);
    assert!(ir::verify(&ir).is_err());
}
