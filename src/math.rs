//! Bounded numerical linear algebra and symbolic univariate polynomials.
use crate::{
    ir::Builtin,
    syntax::{self, Expr, ExprKind as E, Op, Span, StmtKind, Ty},
    vm::Value,
    Error, Result,
};

const VECTOR_LIMIT: usize = 4096;
const MATRIX_LIMIT: usize = 256;
const DEGREE: usize = 32;

fn error(s: Span, message: &str) -> Error {
    Error::new(s, message)
}
pub(crate) fn charge(fuel: &mut u64, work: u64, s: Span) -> Result<()> {
    *fuel = fuel
        .checked_sub(work)
        .ok_or_else(|| error(s, "Instruction budget exhausted in mathematical operation"))?;
    Ok(())
}
pub(crate) fn scalar(v: &Value, s: Span) -> Result<f64> {
    match v {
        Value::Float(x, 0.0) if x.is_finite() => Ok(*x),
        _ => Err(error(
            s,
            "Expected an inactive finite Float (active differentiation is unsupported here)",
        )),
    }
}
fn finite(x: f64, s: Span) -> Result<f64> {
    if x.is_finite() {
        Ok(x)
    } else {
        Err(error(s, "Non-finite mathematical result"))
    }
}
pub(crate) fn vector(v: &Value, s: Span) -> Result<Vec<f64>> {
    let Value::Array(Ty::Float, values) = v else {
        return Err(error(s, "Expected Float vector"));
    };
    if values.is_empty() || values.len() > VECTOR_LIMIT {
        return Err(error(s, "Vector length must be 1..4096"));
    }
    values.iter().map(|v| scalar(v, s)).collect()
}
fn matrix(v: &Value, s: Span) -> Result<Vec<Vec<f64>>> {
    let Value::Array(t, rows) = v else {
        return Err(error(s, "Expected Float matrix"));
    };
    if *t != Ty::Array(Box::new(Ty::Float)) || rows.is_empty() || rows.len() > MATRIX_LIMIT {
        return Err(error(s, "Matrix requires 1..256 rows"));
    }
    let mut out = Vec::with_capacity(rows.len());
    for row in rows.iter() {
        let row = vector(row, s)?;
        if row.len() > MATRIX_LIMIT || out.first().is_some_and(|r: &Vec<f64>| r.len() != row.len())
        {
            return Err(error(s, "Matrix must be rectangular with 1..256 columns"));
        }
        out.push(row);
    }
    Ok(out)
}
pub(crate) fn vector_value(values: Vec<f64>, s: Span) -> Result<Value> {
    let items = values
        .into_iter()
        .map(|x| finite(x, s).map(Value::float))
        .collect::<Result<Vec<_>>>()?;
    Ok(Value::Array(Ty::Float, items.into()))
}
fn matrix_value(rows: Vec<Vec<f64>>, s: Span) -> Result<Value> {
    let items = rows
        .into_iter()
        .map(|row| vector_value(row, s))
        .collect::<Result<Vec<_>>>()?;
    Ok(Value::Array(Ty::Array(Box::new(Ty::Float)), items.into()))
}
fn dot(a: &[f64], b: &[f64], s: Span) -> Result<f64> {
    if a.len() != b.len() {
        return Err(error(s, "Incompatible linear algebra dimensions"));
    }
    a.iter()
        .zip(b)
        .try_fold(0.0, |sum, (x, y)| finite(sum + x * y, s))
}
pub(crate) fn evaluate(b: Builtin, args: &[Value], fuel: &mut u64, s: Span) -> Result<Value> {
    use Builtin::*;
    match (b, args) {
        (VecAdd, [a, b]) => {
            let (a, b) = (vector(a, s)?, vector(b, s)?);
            if a.len() != b.len() {
                return Err(error(s, "Vector lengths differ"));
            }
            charge(fuel, a.len() as u64, s)?;
            vector_value(a.into_iter().zip(b).map(|(x, y)| x + y).collect(), s)
        }
        (Scale, [k, a]) => {
            let (k, a) = (scalar(k, s)?, vector(a, s)?);
            charge(fuel, a.len() as u64, s)?;
            vector_value(a.into_iter().map(|x| k * x).collect(), s)
        }
        (Norm, [a]) => {
            let a = vector(a, s)?;
            charge(fuel, a.len() as u64, s)?;
            Ok(Value::float(finite(
                a.into_iter().fold(0.0_f64, f64::hypot),
                s,
            )?))
        }
        (Transpose, [a]) => {
            let a = matrix(a, s)?;
            charge(fuel, (a.len() * a[0].len()) as u64, s)?;
            matrix_value(
                (0..a[0].len())
                    .map(|j| a.iter().map(|row| row[j]).collect())
                    .collect(),
                s,
            )
        }
        (MatMul, [a, b]) => {
            let (a, b) = (matrix(a, s)?, matrix(b, s)?);
            if a[0].len() != b.len() {
                return Err(error(s, "Incompatible matrix dimensions"));
            }
            charge(fuel, (a.len() * b.len() * b[0].len()) as u64, s)?;
            let cols: Vec<Vec<f64>> = (0..b[0].len())
                .map(|j| b.iter().map(|row| row[j]).collect())
                .collect();
            let c = a
                .iter()
                .map(|r| {
                    cols.iter()
                        .map(|c| dot(r, c, s))
                        .collect::<Result<Vec<_>>>()
                })
                .collect::<Result<Vec<_>>>()?;
            matrix_value(c, s)
        }
        (MatVec, [a, b]) => {
            let (a, b) = (matrix(a, s)?, vector(b, s)?);
            if a[0].len() != b.len() {
                return Err(error(s, "Incompatible matrix/vector dimensions"));
            }
            charge(fuel, (a.len() * b.len()) as u64, s)?;
            vector_value(
                a.iter()
                    .map(|r| dot(r, &b, s))
                    .collect::<Result<Vec<_>>>()?,
                s,
            )
        }
        (Solve, [a, b]) => {
            let (mut a, mut b) = (matrix(a, s)?, vector(b, s)?);
            let n = a.len();
            if a[0].len() != n || b.len() != n {
                return Err(error(
                    s,
                    "solve requires a square matrix and matching vector",
                ));
            }
            charge(fuel, (n * n * n + n * n) as u64, s)?;
            for k in 0..n {
                let pivot = (k..n)
                    .max_by(|&i, &j| a[i][k].abs().total_cmp(&a[j][k].abs()))
                    .unwrap();
                if a[pivot][k] == 0.0 {
                    return Err(error(s, "Singular matrix"));
                }
                a.swap(k, pivot);
                b.swap(k, pivot);
                for i in k + 1..n {
                    let factor = finite(a[i][k] / a[k][k], s)?;
                    a[i][k] = 0.0;
                    for j in k + 1..n {
                        a[i][j] = finite(a[i][j] - factor * a[k][j], s)?;
                    }
                    b[i] = finite(b[i] - factor * b[k], s)?;
                }
            }
            let mut x = vec![0.0; n];
            for i in (0..n).rev() {
                x[i] = finite((b[i] - dot(&a[i][i + 1..], &x[i + 1..], s)?) / a[i][i], s)?;
            }
            vector_value(x, s)
        }
        (SymSimplify | SymDiff, [Value::Text(text), Value::Text(var)]) => {
            charge(fuel, (text.len() as u64).saturating_mul(128).max(1), s)?;
            let p = polynomial(text, var, s)?;
            let p = if b == SymDiff { derivative(&p, s)? } else { p };
            Ok(Value::Text(format_poly(&p, var)))
        }
        (SymEval, [Value::Text(text), Value::Text(var), x]) => {
            charge(fuel, (text.len() as u64).saturating_mul(128).max(1), s)?;
            let p = polynomial(text, var, s)?;
            let x = scalar(x, s)?;
            Ok(Value::float(
                p.iter().rev().try_fold(0.0, |a, c| finite(a * x + c, s))?,
            ))
        }
        _ => Err(error(s, "Invalid mathematical operation")),
    }
}

type Poly = Vec<f64>;
fn trim(mut p: Poly) -> Poly {
    while p.len() > 1 && p.last() == Some(&0.0) {
        p.pop();
    }
    p
}
fn add(a: &Poly, b: &Poly, sign: f64, s: Span) -> Result<Poly> {
    let mut p = vec![0.0; a.len().max(b.len())];
    for (i, x) in a.iter().enumerate() {
        p[i] = *x;
    }
    for (i, x) in b.iter().enumerate() {
        p[i] = finite(p[i] + sign * x, s)?;
    }
    Ok(trim(p))
}
fn mul(a: &Poly, b: &Poly, s: Span) -> Result<Poly> {
    if a.len() + b.len() - 2 > DEGREE {
        return Err(error(s, "Symbolic polynomial degree exceeds 32"));
    }
    let mut p = vec![0.0; a.len() + b.len() - 1];
    for (i, x) in a.iter().enumerate() {
        for (j, y) in b.iter().enumerate() {
            p[i + j] = finite(p[i + j] + x * y, s)?;
        }
    }
    Ok(trim(p))
}
fn lower_poly(e: &Expr, var: &str, s: Span, depth: usize) -> Result<Poly> {
    if depth >= 128 {
        return Err(error(s, "Symbolic expression depth exceeds 128"));
    }
    match &e.0 {
        E::Int(n) => Ok(vec![*n as f64]),
        E::Float(n) => Ok(vec![*n]),
        E::Name(n) if n == var => Ok(vec![0.0, 1.0]),
        E::Unary(Op::Neg, a) => Ok(lower_poly(a, var, s, depth + 1)?
            .into_iter()
            .map(|x| -x)
            .collect()),
        E::Binary(Op::Pow, a, b) => {
            let E::Int(n) = b.0 else {
                return Err(error(
                    s,
                    "Symbolic powers require a literal integer exponent",
                ));
            };
            if !(0..=DEGREE as i64).contains(&n) {
                return Err(error(s, "Symbolic exponent must be 0..32"));
            }
            let a = lower_poly(a, var, s, depth + 1)?;
            let mut p = vec![1.0];
            for _ in 0..n {
                p = mul(&p, &a, s)?;
            }
            Ok(p)
        }
        E::Binary(op, a, b) => {
            let a = lower_poly(a, var, s, depth + 1)?;
            let b = lower_poly(b, var, s, depth + 1)?;
            match op{
                Op::Add=>add(&a,&b,1.0,s),Op::Sub=>add(&a,&b,-1.0,s),Op::Mul=>mul(&a,&b,s),
                Op::Div if b.len()==1 && b[0]!=0.0 =>Ok(trim(a.into_iter().map(|x|finite(x/b[0],s)).collect::<Result<Vec<_>>>()?)),
                _=>Err(error(s,"Unsupported symbolic operation: use polynomial addition, subtraction, multiplication, constant division and integer powers")),
            }
        }
        _ => Err(error(
            s,
            "Symbolic expression must be a univariate polynomial",
        )),
    }
}
fn polynomial(src: &str, var: &str, s: Span) -> Result<Poly> {
    let valid = !var.is_empty()
        && var
            .bytes()
            .next()
            .is_some_and(|b| b.is_ascii_alphabetic() || b == b'_')
        && var.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
    if !valid || src.len() > 4096 {
        return Err(error(s, "Invalid symbolic variable or expression length"));
    }
    let ast = syntax::parse(&format!("print({src});"))
        .map_err(|e| Error::new(s, format!("Invalid symbolic expression: {}", e.message)))?;
    if !ast.functions.is_empty() || ast.entry.len() != 1 {
        return Err(error(s, "Expected exactly one symbolic expression"));
    }
    let StmtKind::Expression(Expr(E::Call(name, args), _)) = &ast.entry[0].0 else {
        return Err(error(s, "Expected symbolic expression"));
    };
    if name != "print" || args.len() != 1 {
        return Err(error(s, "Expected one symbolic expression"));
    }
    lower_poly(&args[0], var, s, 0)
}
fn derivative(p: &Poly, s: Span) -> Result<Poly> {
    if p.len() == 1 {
        return Ok(vec![0.0]);
    }
    Ok(trim(
        p.iter()
            .enumerate()
            .skip(1)
            .map(|(i, c)| finite(*c * i as f64, s))
            .collect::<Result<Vec<_>>>()?,
    ))
}
fn format_poly(p: &Poly, var: &str) -> String {
    let mut out = String::new();
    for (i, &c) in p.iter().enumerate().rev() {
        if c == 0.0 {
            continue;
        }
        if c < 0.0 {
            out.push_str(if out.is_empty() { "-" } else { " - " });
        } else if !out.is_empty() {
            out.push_str(" + ");
        }
        let a = c.abs();
        if i == 0 || a != 1.0 {
            let mut n = a.to_string();
            if !n.contains(['.', 'e', 'E']) {
                n.push_str(".0");
            }
            out.push_str(&n);
            if i > 0 {
                out.push('*');
            }
        }
        if i > 0 {
            out.push_str(var);
            if i > 1 {
                out.push('^');
                out.push_str(&i.to_string());
            }
        }
    }
    if out.is_empty() {
        "0.0".into()
    } else {
        out
    }
}
