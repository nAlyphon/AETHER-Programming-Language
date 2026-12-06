//! Verification conditions for an explicitly bounded Int/Bool fragment.
use crate::{
    ir,
    syntax::{self, Expr, ExprKind as E, Function, Op, Stmt, StmtKind, Ty},
    Result,
};
use std::{
    collections::HashMap,
    io::Write,
    process::{Command, Stdio},
};

#[derive(Clone, Debug)]
pub enum Outcome {
    Proven,
    Disproven(String),
    Unknown(String),
}
#[derive(Clone)]
struct Term {
    expr: String,
    safe: String,
    ty: Ty,
}
fn value(expr: String, ty: Ty) -> Term {
    Term {
        expr,
        safe: "true".into(),
        ty,
    }
}
fn bounded(text: &str) -> String {
    format!("(and (<= (- 9223372036854775808) {text}) (<= {text} 9223372036854775807))")
}
fn and(parts: &[String]) -> String {
    if parts.is_empty() {
        "true".into()
    } else {
        format!("(and {})", parts.join(" "))
    }
}
fn expression(x: &Expr, names: &HashMap<String, Term>) -> Option<Term> {
    let result = match &x.0 {
        E::Int(i) => value(
            if *i < 0 {
                format!("(- {})", i.unsigned_abs())
            } else {
                i.to_string()
            },
            Ty::Int,
        ),
        E::Bool(b) => value(b.to_string(), Ty::Bool),
        E::Name(n) => names.get(n)?.clone(),
        E::Unary(op, x) => {
            let a = expression(x, names)?;
            let (expr, ty) = match (op, a.ty) {
                (Op::Neg, Ty::Int) => (format!("(- {})", a.expr), Ty::Int),
                (Op::Not, Ty::Bool) => (format!("(not {})", a.expr), Ty::Bool),
                _ => return None,
            };
            let safe = if ty == Ty::Int {
                format!("(and {} {})", a.safe, bounded(&expr))
            } else {
                a.safe
            };
            Term { expr, safe, ty }
        }
        E::Binary(op, x, y) => {
            let a = expression(x, names)?;
            let b = expression(y, names)?;
            use Op::*;
            let (symbol, ty) = match op {
                Add => ("+", Ty::Int),
                Sub => ("-", Ty::Int),
                Mul => ("*", Ty::Int),
                Eq => ("=", Ty::Bool),
                Ne => ("distinct", Ty::Bool),
                Lt => ("<", Ty::Bool),
                Le => ("<=", Ty::Bool),
                Gt => (">", Ty::Bool),
                Ge => (">=", Ty::Bool),
                And => ("and", Ty::Bool),
                Or => ("or", Ty::Bool),
                _ => return None,
            };
            let expr = format!("({symbol} {} {})", a.expr, b.expr);
            let safe = match op {
                And => format!("(and {} (=> {} {}))", a.safe, a.expr, b.safe),
                Or => format!("(and {} (=> (not {}) {}))", a.safe, a.expr, b.safe),
                _ if ty == Ty::Int => format!("(and {} {} {})", a.safe, b.safe, bounded(&expr)),
                _ => format!("(and {} {})", a.safe, b.safe),
            };
            Term { expr, safe, ty }
        }
        _ => return None,
    };
    Some(result)
}
fn query(f: &Function) -> Option<String> {
    if f.stochastic || f.ensures.is_empty() || !matches!(f.returns, Ty::Int | Ty::Bool) {
        return None;
    }
    let [Stmt(StmtKind::Return(Some(body)), _)] = f.body.as_slice() else {
        return None;
    };
    let mut names = HashMap::new();
    let mut text = String::from("(set-option :timeout 2500)\n");
    for (i, (name, ty)) in f.args.iter().enumerate() {
        let variable = format!("a{i}");
        let sort = match ty {
            Ty::Int => "Int",
            Ty::Bool => "Bool",
            _ => return None,
        };
        text.push_str(&format!("(declare-const {variable} {sort})\n"));
        if *ty == Ty::Int {
            text.push_str(&format!("(assert {})\n", bounded(&variable)));
        }
        names.insert(name.clone(), value(variable, ty.clone()));
    }
    let mut fails = Vec::new();
    let mut accepted = Vec::new();
    for pre in &f.requires {
        let p = expression(pre, &names)?;
        fails.push(format!("(and {} (not {}))", and(&accepted), p.safe));
        accepted.push(p.safe);
        accepted.push(p.expr);
    }
    let returned = expression(body, &names)?;
    let mut safe = vec![returned.safe.clone()];
    names.insert("result".into(), value(returned.expr, f.returns.clone()));
    for post in &f.ensures {
        let p = expression(post, &names)?;
        safe.push(p.safe);
        safe.push(p.expr);
    }
    fails.push(format!("(and {} (not {}))", and(&accepted), and(&safe)));
    text.push_str(&format!("(assert (or {}))\n(check-sat)\n", fails.join(" ")));
    Some(text)
}
fn solve(solver: &str, text: &str) -> std::io::Result<String> {
    let mut child = Command::new(solver)
        .arg("-in")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    child.stdin.take().unwrap().write_all(text.as_bytes())?;
    let output = child.wait_with_output()?;
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}
pub fn verify(source: &str, solver: &str) -> Result<Vec<(String, Outcome)>> {
    let ast = syntax::parse(source)?;
    ir::verify(&ir::lower(&ast)?)?;
    Ok(ast
        .functions
        .iter()
        .filter(|f| !f.ensures.is_empty())
        .map(|f| {
            let result = if let Some(smt) = query(f) {
                match solve(solver, &smt) {
                    Ok(text) if text.lines().next() == Some("unsat") => Outcome::Proven,
                    Ok(text) if text.lines().next() == Some("sat") => {
                        let model = solve(solver, &(smt + "(get-model)\n")).unwrap_or_default();
                        let names = f
                            .args
                            .iter()
                            .enumerate()
                            .map(|(i, (n, _))| format!("a{i}={n}"))
                            .collect::<Vec<_>>()
                            .join(", ");
                        Outcome::Disproven(format!("{names}\n{}", model.trim()))
                    }
                    Ok(text) => Outcome::Unknown(format!("Solver response: {}", text.trim())),
                    Err(e) => Outcome::Unknown(format!("Cannot execute solver: {e}")),
                }
            } else {
                Outcome::Unknown("Contract uses an unsupported type, operator, or body".into())
            };
            (f.name.clone(), result)
        })
        .collect())
}
