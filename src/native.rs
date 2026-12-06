//! Lower verified scalar stack IR to typed Rust control flow for rustc/LLVM AOT.
use crate::{
    ir::{self, Builtin, Effect, Inst, Program},
    syntax::{Op, Span, Ty},
    vm::Value,
    Error, Result,
};
use std::{collections::BTreeSet, fmt::Write};

fn rust_type(ty: &Ty, s: Span) -> Result<&'static str> {
    Ok(match ty {
        Ty::Int => "i64",
        Ty::Float => "f64",
        Ty::Bool => "bool",
        Ty::Unit => "()",
        _ => {
            return Err(Error::new(
                s,
                format!("Native backend does not support {ty:?}"),
            ))
        }
    })
}
fn slot(ty: &Ty, n: usize, s: Span) -> Result<String> {
    Ok(format!(
        "s{n}_{}",
        match rust_type(ty, s)? {
            "()" => "unit",
            other => other,
        }
    ))
}
fn assign(out: &mut String, var: &str, expr: &str) {
    writeln!(out, "{var} = {expr};").unwrap();
}
fn fault(name: &str, s: Span) -> String {
    format!("\"{name} @{}:{}\"", s.0, s.1)
}
pub fn emit(program: &Program) -> Result<String> {
    let maps = ir::stack_map(program)?;
    let mut out = String::from(
        r#"#![allow(dead_code, unused_assignments, unused_mut, unused_variables, unused_parens)]
fn finite(x:f64, msg:&str) -> f64 { assert!(x.is_finite(), "{}", msg); x }
fn tick(fuel:&mut u64,msg:&str) { assert!(*fuel>0,"{}", msg); *fuel-=1; }
"#,
    );
    for (id, f) in program.functions.iter().enumerate() {
        let origin = f.code[0].1;
        if f.effect == Effect::Random {
            return Err(Error::new(
                origin,
                "Native backend supports only deterministic scalar programs",
            ));
        }
        let args = f
            .args
            .iter()
            .enumerate()
            .map(|(i, t)| Ok(format!("mut l{i}:{}", rust_type(t, origin)?)))
            .collect::<Result<Vec<_>>>()?;
        write!(
            out,
            "fn f{id}(fuel:&mut u64, output:&mut Vec<String>, depth:usize"
        )
        .unwrap();
        for arg in args {
            write!(out, ",{arg}").unwrap();
        }
        writeln!(out, ")->{} {{", rust_type(&f.returns, origin)?).unwrap();
        writeln!(out, "assert!(depth<128,\"Call depth limit exceeded\");").unwrap();
        for (i, t) in f.locals.iter().enumerate().skip(f.args.len()) {
            writeln!(
                out,
                "let mut l{i}:{}=Default::default();",
                rust_type(t, origin)?
            )
            .unwrap();
        }
        let states = &maps[id];
        let mut slots = BTreeSet::new();
        let mut starts = BTreeSet::from([0]);
        for (pc, ((op, s), state)) in f.code.iter().zip(states).enumerate() {
            for (i, t) in state.iter().enumerate() {
                slots.insert((slot(t, i, *s)?, rust_type(t, *s)?));
            }
            if let Inst::Jump(dst) | Inst::False(dst) = op {
                starts.insert(*dst);
                if pc + 1 < f.code.len() {
                    starts.insert(pc + 1);
                }
            } else if matches!(op, Inst::Return) && pc + 1 < f.code.len() {
                starts.insert(pc + 1);
            }
        }
        for (name, ty) in slots {
            writeln!(out, "let mut {name}:{ty}=Default::default();").unwrap();
        }
        writeln!(out, "let mut pc=0usize; loop {{ match pc {{").unwrap();
        for (pc, (op, s)) in f.code.iter().enumerate() {
            if starts.contains(&pc) {
                writeln!(out, "{pc} => {{").unwrap();
            }
            let here = &states[pc];
            let n = here.len();
            let at = |i: usize| slot(&here[i], i, *s);
            let dest = |i: usize| slot(&states[pc + 1][i], i, *s);
            let unsupported = || Error::new(*s, "Instruction is outside the native scalar subset");
            let error = fault("Numeric trap", *s);
            writeln!(
                out,
                "tick(fuel,{});",
                fault("Instruction budget exhausted", *s)
            )
            .unwrap();
            match op {
                Inst::Push(v) => {
                    let value = match v {
                        Value::Int(i) => format!("{i}_i64"),
                        Value::Float(x, _) => format!("f64::from_bits({})", x.to_bits()),
                        Value::Bool(x) => x.to_string(),
                        Value::Unit => "()".into(),
                        _ => return Err(unsupported()),
                    };
                    assign(&mut out, &dest(n)?, &value);
                }
                Inst::Load(i) => assign(&mut out, &dest(n)?, &format!("l{i}")),
                Inst::Store(i) => assign(&mut out, &format!("l{i}"), &at(n - 1)?),
                Inst::Unary(operator) => {
                    let expr = match operator {
                        Op::Not => format!("!{}", at(n - 1)?),
                        Op::Neg if here[n - 1] == Ty::Int => {
                            format!("{}.checked_neg().expect({error})", at(n - 1)?)
                        }
                        Op::Neg => format!("-{}", at(n - 1)?),
                        _ => return Err(unsupported()),
                    };
                    assign(&mut out, &dest(n - 1)?, &expr);
                }
                Inst::Binary(operator) => {
                    let x = at(n - 2)?;
                    let y = at(n - 1)?;
                    use Op::*;
                    let expr = match operator {
                        Eq | Ne | Lt | Le | Gt | Ge => {
                            let text = match operator {
                                Eq => "==",
                                Ne => "!=",
                                Lt => "<",
                                Le => "<=",
                                Gt => ">",
                                _ => ">=",
                            };
                            format!("{x}{text}{y}")
                        }
                        Pow if here[n - 2] == Ty::Int => format!(
                            "{x}.checked_pow(u32::try_from({y}).expect({error})).expect({error})"
                        ),
                        Pow => format!("finite({x}.powf({y}),{error})"),
                        Add | Sub | Mul | Div if here[n - 2] == Ty::Int => {
                            let method = match operator {
                                Add => "add",
                                Sub => "sub",
                                Mul => "mul",
                                _ => "div",
                            };
                            format!("{x}.checked_{method}({y}).expect({error})")
                        }
                        Add | Sub | Mul | Div => {
                            let token = match operator {
                                Add => "+",
                                Sub => "-",
                                Mul => "*",
                                _ => "/",
                            };
                            format!("finite({x}{token}{y},{error})")
                        }
                        _ => return Err(unsupported()),
                    };
                    assign(&mut out, &dest(n - 2)?, &expr);
                }
                Inst::Call(target) => {
                    let start = n - program.functions[*target].args.len();
                    let mut expr = format!("f{target}(fuel,output,depth+1");
                    for i in start..n {
                        write!(expr, ",{}", at(i)?).unwrap();
                    }
                    expr.push(')');
                    assign(&mut out, &dest(start)?, &expr);
                }
                Inst::Builtin(b, count) => {
                    use Builtin::*;
                    let start = n - count;
                    let x = at(start)?;
                    let expr = match b {
                        Float => format!("{x} as f64"),
                        Exp | Log | Sqrt | Sin | Cos | Abs => {
                            let method = match b {
                                Exp => "exp",
                                Log => "ln",
                                Sqrt => "sqrt",
                                Sin => "sin",
                                Cos => "cos",
                                _ => "abs",
                            };
                            format!("finite({x}.{method}(),{error})")
                        }
                        Print => {
                            let value = if here[start] == Ty::Unit {
                                "\"()\".to_owned()".into()
                            } else {
                                format!("{x}.to_string()")
                            };
                            writeln!(out,"assert!(output.len()<10000,\"Output limit exceeded\"); output.push({value});").unwrap();
                            "()".into()
                        }
                        Assert => {
                            writeln!(out, "assert!({x},{}) ;", fault("Assertion failed", *s))
                                .unwrap();
                            "()".into()
                        }
                        _ => return Err(unsupported()),
                    };
                    assign(&mut out, &dest(start)?, &expr);
                }
                Inst::Assert(message) => {
                    writeln!(out, "assert!({},{});", at(n - 1)?, fault(message, *s)).unwrap();
                }
                Inst::False(dst) => {
                    writeln!(
                        out,
                        "pc=if {} {{ {} }} else {{ {dst} }}; }}",
                        at(n - 1)?,
                        pc + 1
                    )
                    .unwrap();
                    continue;
                }
                Inst::Jump(dst) => {
                    writeln!(out, "pc={dst}; }}").unwrap();
                    continue;
                }
                Inst::Return => {
                    writeln!(out, "return {}; }}", at(n - 1)?).unwrap();
                    continue;
                }
                Inst::Nop | Inst::Drop => {}
                _ => return Err(unsupported()),
            }
            if starts.contains(&(pc + 1)) {
                writeln!(out, "pc={}; }}", pc + 1).unwrap();
            }
        }
        out.push_str("_=>unreachable!(), } } }\n");
    }
    writeln!(out,
        "fn main() {{ let mut output=Vec::new(); let mut fuel=100_000_000; let start=std::time::Instant::now();
let _=f{}(&mut fuel,&mut output,0); let elapsed=start.elapsed().as_nanos();
for line in output {{ println!(\"{{line}}\"); }}
if std::env::args().any(|a| a==\"--metrics\") {{ eprintln!(\"{{elapsed}}\"); }} }}",program.entry).unwrap();
    Ok(out)
}
