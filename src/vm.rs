use crate::ir::{self, Builtin, Higher, Inst, Program};
use crate::math;
use crate::syntax::{Op, Span, Ty};
use crate::{Error, Result};
use std::fmt;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Distribution {
    Normal(f64, f64),
    Uniform(f64, f64),
    Bernoulli(f64),
    Exponential(f64),
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sample {
    pub count: u64,
    pub mean: f64,
    pub variance: f64,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Int(i64),
    Float(f64, f64),
    Bool(bool),
    Text(String),
    Unit,
    Array(Ty, Arc<[Value]>),
    Distribution(Distribution),
    Sample(Sample),
}
impl Value {
    pub fn float(x: f64) -> Self {
        Self::Float(x, 0.0)
    }
    pub fn ty(&self) -> Ty {
        match self {
            Self::Int(_) => Ty::Int,
            Self::Float(..) => Ty::Float,
            Self::Bool(_) => Ty::Bool,
            Self::Text(_) => Ty::String,
            Self::Unit => Ty::Unit,
            Self::Array(t, _) => Ty::Array(Box::new(t.clone())),
            Self::Distribution(_) => Ty::Dist,
            Self::Sample(_) => Ty::Sample,
        }
    }
}
impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Int(n) => write!(f, "{n}"),
            Self::Float(x, _) => write!(f, "{x}"),
            Self::Bool(b) => write!(f, "{b}"),
            Self::Text(s) => write!(f, "{s}"),
            Self::Unit => write!(f, "()"),
            Self::Distribution(d) => write!(f, "{d:?}"),
            Self::Sample(d) => write!(
                f,
                "Sample(n={}, mean={}, variance={})",
                d.count, d.mean, d.variance
            ),
            Self::Array(_, xs) => {
                write!(f, "[")?;
                for (i, x) in xs.iter().enumerate() {
                    if i > 0 {
                        write!(f, ", ")?;
                    }
                    write!(f, "{x}")?;
                }
                write!(f, "]")
            }
        }
    }
}
fn bad<T>(span: Span, message: impl Into<String>) -> Result<T> {
    Err(Error::new(span, message))
}
fn checked_float(value: f64, tangent: f64, s: Span) -> Result<Value> {
    if value.is_finite() && tangent.is_finite() {
        Ok(Value::Float(value, tangent))
    } else {
        bad(s, "Non-finite floating-point result or derivative")
    }
}
fn checked_int(result: Option<i64>, s: Span) -> Result<Value> {
    result
        .map(Value::Int)
        .ok_or_else(|| Error::new(s, "Integer overflow or invalid division/exponent"))
}
pub fn unary(op: Op, arg: Value, s: Span) -> Result<Value> {
    match (op, arg) {
        (Op::Not, Value::Bool(b)) => Ok(Value::Bool(!b)),
        (Op::Neg, Value::Int(i)) => checked_int(i.checked_neg(), s),
        (Op::Neg, Value::Float(x, dx)) => checked_float(-x, -dx, s),
        _ => bad(s, "Invalid unary operation"),
    }
}
pub fn binary(op: Op, a: Value, b: Value, s: Span) -> Result<Value> {
    use Op::*;
    let logic = |v| Ok(Value::Bool(v));
    match (a, b) {
        (Value::Int(x), Value::Int(y)) => {
            let result = match op {
                Add => x.checked_add(y),
                Sub => x.checked_sub(y),
                Mul => x.checked_mul(y),
                Div => x.checked_div(y),
                Pow => u32::try_from(y)
                    .ok()
                    .and_then(|exponent| x.checked_pow(exponent)),
                Eq => return logic(x == y),
                Ne => return logic(x != y),
                Lt => return logic(x < y),
                Le => return logic(x <= y),
                Gt => return logic(x > y),
                Ge => return logic(x >= y),
                _ => return bad(s, "Invalid integer operator"),
            };
            checked_int(result, s)
        }
        (Value::Float(x, dx), Value::Float(y, dy)) => match op {
            Add => checked_float(x + y, dx + dy, s),
            Sub => checked_float(x - y, dx - dy, s),
            Mul => checked_float(x * y, dx * y + x * dy, s),
            Div if y != 0.0 => checked_float(x / y, (dx - (x / y) * dy) / y, s),
            Pow => {
                let value = x.powf(y);
                let first = if dx == 0.0 || y == 0.0 {
                    0.0
                } else {
                    y * x.powf(y - 1.0) * dx
                };
                let second = if dy == 0.0 { 0.0 } else { value * x.ln() * dy };
                checked_float(value, first + second, s)
            }
            Eq => logic(x == y),
            Ne => logic(x != y),
            Lt => logic(x < y),
            Le => logic(x <= y),
            Gt => logic(x > y),
            Ge => logic(x >= y),
            _ => bad(s, "Invalid floating-point operator or division by zero"),
        },
        (Value::Bool(x), Value::Bool(y)) => match op {
            Eq => logic(x == y),
            Ne => logic(x != y),
            _ => bad(s, "Invalid Boolean operator"),
        },
        (Value::Text(x), Value::Text(y)) => match op {
            Eq => logic(x == y),
            Ne => logic(x != y),
            _ => bad(s, "Invalid string operator"),
        },
        _ => bad(s, "Mismatched operands"),
    }
}
#[derive(Clone, Copy)]
struct Rng(u64);
impl Rng {
    fn open(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut x = self.0;
        x = (x ^ (x >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94d049bb133111eb);
        x ^= x >> 31;
        ((x >> 12) as f64 + 0.5) * (1.0 / 4503599627370496.0)
    }
}
impl Distribution {
    fn draw(self, rng: &mut Rng) -> f64 {
        let u = rng.open();
        match self {
            Self::Normal(mu, sigma) => {
                mu + sigma * (-2.0 * u.ln()).sqrt() * (std::f64::consts::TAU * rng.open()).cos()
            }
            Self::Uniform(lo, hi) => lo + (hi - lo) * u,
            Self::Bernoulli(p) => {
                if u < p {
                    1.0
                } else {
                    0.0
                }
            }
            Self::Exponential(rate) => -u.ln() / rate,
        }
    }
    fn mean(self) -> f64 {
        match self {
            Self::Normal(mu, _) => mu,
            Self::Uniform(a, b) => a / 2.0 + b / 2.0,
            Self::Bernoulli(p) => p,
            Self::Exponential(r) => 1.0 / r,
        }
    }
    fn var(self) -> f64 {
        match self {
            Self::Normal(_, s) => s * s,
            Self::Uniform(a, b) => (b - a).powi(2) / 12.0,
            Self::Bernoulli(p) => p * (1.0 - p),
            Self::Exponential(r) => (1.0 / r).powi(2),
        }
    }
    fn density(self, x: f64) -> f64 {
        match self {
            Self::Normal(mu, s) => {
                let z = (x - mu) / s;
                (-0.5 * z * z).exp() / 2.5066282746310002 / s
            }
            Self::Uniform(a, b) => {
                if x >= a && x <= b {
                    1.0 / (b - a)
                } else {
                    0.0
                }
            }
            Self::Bernoulli(p) => {
                if x == 0.0 {
                    1.0 - p
                } else if x == 1.0 {
                    p
                } else {
                    0.0
                }
            }
            Self::Exponential(r) => {
                if x >= 0.0 {
                    r * (-r * x).exp()
                } else {
                    0.0
                }
            }
        }
    }
    fn cdf(self, x: f64) -> f64 {
        match self {
            Self::Normal(mu, s) => {
                let z = (x - mu) / s;
                let t = 1.0 / (1.0 + 0.2316419 * z.abs());
                let tail = (-0.5 * z * z).exp() / 2.5066282746310002
                    * t
                    * (0.31938153
                        + t * (-0.356563782
                            + t * (1.781477937 + t * (-1.821255978 + t * 1.330274429))));
                if z < 0.0 {
                    tail
                } else {
                    1.0 - tail
                }
            }
            Self::Uniform(a, b) => {
                if x <= a {
                    0.0
                } else if x >= b {
                    1.0
                } else {
                    (x - a) / (b - a)
                }
            }
            Self::Bernoulli(p) => {
                if x < 0.0 {
                    0.0
                } else if x < 1.0 {
                    1.0 - p
                } else {
                    1.0
                }
            }
            Self::Exponential(r) => {
                if x < 0.0 {
                    0.0
                } else {
                    -(-r * x).exp_m1()
                }
            }
        }
    }
}
pub struct Execution {
    pub output: Vec<String>,
    pub trace: Vec<String>,
    pub steps: u64,
}
pub fn execute(program: &Program, fuel: u64, trace: bool) -> Result<Execution> {
    ir::verify(program)?;
    execute_verified(program, fuel, trace)
}
pub fn benchmark(program: &Program, fuel: u64, repeats: usize) -> Result<(u64, Vec<u128>)> {
    ir::verify(program)?;
    let warmup = execute_verified(program, fuel, false)?;
    let mut times = Vec::new();
    for _ in 0..repeats {
        let start = std::time::Instant::now();
        let run = execute_verified(program, fuel, false)?;
        times.push(start.elapsed().as_nanos());
        std::hint::black_box(run);
    }
    Ok((warmup.steps, times))
}
pub(crate) fn execute_verified(program: &Program, fuel: u64, trace: bool) -> Result<Execution> {
    let mut vm = Machine {
        program,
        fuel,
        rng: None,
        output: vec![],
        trace: vec![],
        tracing: trace,
    };
    vm.call(program.entry, vec![], 0, false)?;
    Ok(Execution {
        output: vm.output,
        trace: vm.trace,
        steps: fuel - vm.fuel,
    })
}
struct Machine<'a> {
    program: &'a Program,
    fuel: u64,
    rng: Option<Rng>,
    output: Vec<String>,
    trace: Vec<String>,
    tracing: bool,
}
impl Machine<'_> {
    fn call(&mut self, id: usize, args: Vec<Value>, depth: usize, dual: bool) -> Result<Value> {
        let f = &self.program.functions[id];
        if depth >= 128 {
            return bad(f.code[0].1, "Call depth limit exceeded");
        }
        let mut local = vec![Value::Unit; f.locals.len()];
        for (i, arg) in args.into_iter().enumerate() {
            local[i] = arg;
        }
        let mut stack = Vec::new();
        let mut pc = 0;
        loop {
            let (op, s) = &f.code[pc];
            if self.fuel == 0 {
                return bad(*s, "Instruction budget exhausted");
            }
            self.fuel -= 1;
            if self.tracing && self.trace.len() < 8192 {
                self.trace.push(format!("{}:{pc} {op:?}", f.name));
            }
            pc += 1;
            let result = match op {
                Inst::Push(v) => v.clone(),
                Inst::Load(i) => local[*i].clone(),
                Inst::Store(i) => {
                    local[*i] = stack.pop().unwrap();
                    continue;
                }
                Inst::Drop => {
                    stack.pop();
                    continue;
                }
                Inst::Nop => continue,
                Inst::Jump(dst) => {
                    pc = *dst;
                    continue;
                }
                Inst::False(dst) => {
                    if stack.pop() == Some(Value::Bool(false)) {
                        pc = *dst;
                    }
                    continue;
                }
                Inst::Assert(message) => {
                    if stack.pop() != Some(Value::Bool(true)) {
                        return bad(*s, *message);
                    }
                    continue;
                }
                Inst::Return => return Ok(stack.pop().unwrap()),
                Inst::Unary(op) => unary(*op, stack.pop().unwrap(), *s)?,
                Inst::Binary(op) => {
                    let b = stack.pop().unwrap();
                    binary(*op, stack.pop().unwrap(), b, *s)?
                }
                Inst::Array(t, len) => {
                    let a = stack.split_off(stack.len() - len);
                    Value::Array(t.clone(), a.into())
                }
                Inst::Call(target) => {
                    let a =
                        stack.split_off(stack.len() - self.program.functions[*target].args.len());
                    self.call(*target, a, depth + 1, dual)?
                }
                Inst::Grad(target) => {
                    if dual {
                        return bad(*s, "Higher derivatives are unsupported");
                    }
                    let Value::Float(x, _) = stack.pop().unwrap() else {
                        unreachable!()
                    };
                    let Value::Float(_, derivative) =
                        self.call(*target, vec![Value::Float(x, 1.0)], depth + 1, true)?
                    else {
                        unreachable!()
                    };
                    Value::float(derivative)
                }
                Inst::Higher(kind, target) => {
                    if dual {
                        return bad(*s, "Differentiation through numerical solvers or parallel operations is unsupported");
                    }
                    let n = match kind {
                        Higher::Rk4 => 4,
                        Higher::Minimize => 3,
                        Higher::ParMap => 2,
                    };
                    let args = stack.split_off(stack.len() - n);
                    self.higher(*kind, *target, &args, depth + 1, *s)?
                }
                Inst::Draw => {
                    let Value::Distribution(d) = stack.pop().unwrap() else {
                        unreachable!()
                    };
                    let rng = self
                        .rng
                        .as_mut()
                        .ok_or_else(|| Error::new(*s, "Sampling outside inference"))?;
                    checked_float(d.draw(rng), 0.0, *s)?
                }
                Inst::Infer(target) => {
                    let Value::Int(seed) = stack.pop().unwrap() else {
                        unreachable!()
                    };
                    let Value::Int(count) = stack.pop().unwrap() else {
                        unreachable!()
                    };
                    if !(2..=1_000_000).contains(&count) {
                        return bad(*s, "Monte Carlo requires 2 to 1,000,000 samples");
                    }
                    let a =
                        stack.split_off(stack.len() - self.program.functions[*target].args.len());
                    let previous = self.rng.replace(Rng(seed as u64));
                    let mut mean = 0.0;
                    let mut m2 = 0.0;
                    for n in 1..=count {
                        let Value::Float(x, _) = self.call(*target, a.clone(), depth + 1, false)?
                        else {
                            unreachable!()
                        };
                        let difference = x - mean;
                        mean += difference / n as f64;
                        m2 += difference * (x - mean);
                        if !mean.is_finite() || !m2.is_finite() {
                            return bad(*s, "Non-finite Monte Carlo moment");
                        }
                    }
                    self.rng = previous;
                    Value::Sample(Sample {
                        count: count as u64,
                        mean,
                        variance: m2.max(0.0) / (count - 1) as f64,
                    })
                }
                Inst::Builtin(b, n) => {
                    let args = stack.split_off(stack.len() - n);
                    self.builtin(*b, &args, *s)?
                }
            };
            stack.push(result);
        }
    }
    fn higher(
        &mut self,
        kind: Higher,
        target: usize,
        args: &[Value],
        depth: usize,
        s: Span,
    ) -> Result<Value> {
        let count = |v: &Value, max: i64| match v {
            Value::Int(n) if (1..=max).contains(n) => Ok(*n as usize),
            _ => bad(s, format!("Iteration/worker count must be 1..{max}")),
        };
        let number = |v: f64| checked_float(v, 0.0, s);
        match kind {
            Higher::Rk4 => {
                let (mut t, mut y, end) = (
                    math::scalar(&args[0], s)?,
                    math::scalar(&args[1], s)?,
                    math::scalar(&args[2], s)?,
                );
                let steps = count(&args[3], 100_000)?;
                let h = math::scalar(&number((end - t) / steps as f64)?, s)?;
                if h == 0.0 {
                    return number(y);
                }
                for _ in 0..steps {
                    math::charge(&mut self.fuel, 1, s)?;
                    let mut f = |t: f64, y: f64| -> Result<f64> {
                        let value =
                            self.call(target, vec![number(t)?, number(y)?], depth, false)?;
                        math::scalar(&value, s)
                    };
                    let k1 = f(t, y)?;
                    let k2 = f(t + h / 2.0, y + h * k1 / 2.0)?;
                    let k3 = f(t + h / 2.0, y + h * k2 / 2.0)?;
                    let k4 = f(t + h, y + h * k3)?;
                    y = math::scalar(&number(y + h * (k1 + 2.0 * k2 + 2.0 * k3 + k4) / 6.0)?, s)?;
                    t = math::scalar(&number(t + h)?, s)?;
                }
                number(y)
            }
            Higher::Minimize => {
                let (mut a, mut b) = (math::scalar(&args[0], s)?, math::scalar(&args[1], s)?);
                let steps = count(&args[2], 10_000)?;
                if a >= b || !(b - a).is_finite() {
                    return bad(s, "minimize requires finite increasing bounds");
                }
                let ratio = (5.0_f64.sqrt() - 1.0) / 2.0;
                let mut f = |x: f64| -> Result<f64> {
                    let value = self.call(target, vec![number(x)?], depth, false)?;
                    math::scalar(&value, s)
                };
                let (mut c, mut d) = (b - ratio * (b - a), a + ratio * (b - a));
                let (mut fc, mut fd) = (f(c)?, f(d)?);
                for _ in 0..steps {
                    if c == d || a == b {
                        break;
                    }
                    if fc <= fd {
                        b = d;
                        d = c;
                        fd = fc;
                        c = b - ratio * (b - a);
                        fc = f(c)?;
                    } else {
                        a = c;
                        c = d;
                        fc = fd;
                        d = a + ratio * (b - a);
                        fd = f(d)?;
                    }
                }
                number(a + (b - a) / 2.0)
            }
            Higher::ParMap => {
                let input = math::vector(&args[0], s)?;
                let workers = count(&args[1], 16)?.min(input.len());
                math::charge(&mut self.fuel, input.len() as u64, s)?;
                let budget = self.fuel / input.len() as u64;
                if budget == 0 {
                    return bad(s, "Instruction budget exhausted in par_map");
                }
                let program = self.program;
                let chunk = input.len().div_ceil(workers);
                let results = std::thread::scope(|scope| -> Result<Vec<(Vec<f64>, u64)>> {
                    let mut handles = Vec::new();
                    for part in input.chunks(chunk) {
                        let handle = std::thread::Builder::new()
                            .spawn_scoped(scope, move || -> Result<(Vec<f64>, u64)> {
                                let mut out = Vec::with_capacity(part.len());
                                let mut consumed = 0;
                                for &x in part {
                                    let mut machine = Machine {
                                        program,
                                        fuel: budget,
                                        rng: None,
                                        output: vec![],
                                        trace: vec![],
                                        tracing: false,
                                    };
                                    let value = machine.call(
                                        target,
                                        vec![Value::float(x)],
                                        depth,
                                        false,
                                    )?;
                                    out.push(math::scalar(&value, s)?);
                                    consumed += budget - machine.fuel;
                                }
                                Ok((out, consumed))
                            })
                            .map_err(|e| {
                                Error::new(s, format!("Could not start parallel worker: {e}"))
                            })?;
                        handles.push(handle);
                    }
                    handles
                        .into_iter()
                        .map(|h| {
                            h.join()
                                .map_err(|_| Error::new(s, "Parallel worker failed"))?
                        })
                        .collect()
                })?;
                let mut out = Vec::with_capacity(input.len());
                for (values, used) in results {
                    math::charge(&mut self.fuel, used, s)?;
                    out.extend(values);
                }
                math::vector_value(out, s)
            }
        }
    }
    fn builtin(&mut self, b: Builtin, args: &[Value], s: Span) -> Result<Value> {
        use Builtin::*;
        use Value::Float as F;
        use Value::{Array, Bool, Distribution as D, Int, Sample, Unit};
        let plain = |x| checked_float(x, 0.0, s);
        match (b, args) {
            (Print, [x]) => {
                if self.output.len() >= 10_000 {
                    return bad(s, "Output limit exceeded");
                }
                self.output.push(x.to_string());
                Ok(Unit)
            }
            (Assert, [Bool(true)]) => Ok(Unit),
            (Assert, [_]) => bad(s, "Assertion failed"),
            (Float, [Int(n)]) => plain(*n as f64),
            (Exp, [F(x, d)]) => checked_float(x.exp(), x.exp() * d, s),
            (Log, [F(x, d)]) => checked_float(x.ln(), d / x, s),
            (Sqrt, [F(x, d)]) => checked_float(
                x.sqrt(),
                if *d == 0.0 { 0.0 } else { d / (2.0 * x.sqrt()) },
                s,
            ),
            (Sin, [F(x, d)]) => checked_float(x.sin(), x.cos() * d, s),
            (Cos, [F(x, d)]) => checked_float(x.cos(), -x.sin() * d, s),
            (Abs, [F(x, d)]) if *x != 0.0 || *d == 0.0 => checked_float(x.abs(), x.signum() * d, s),
            (Normal, [F(a, 0.0), F(b, 0.0)]) if *b > 0.0 => Ok(D(Distribution::Normal(*a, *b))),
            (Uniform, [F(a, 0.0), F(b, 0.0)]) if a < b && (b - a).is_finite() => {
                Ok(D(Distribution::Uniform(*a, *b)))
            }
            (Bernoulli, [F(p, 0.0)]) if (0.0..=1.0).contains(p) => {
                Ok(D(Distribution::Bernoulli(*p)))
            }
            (Exponential, [F(r, 0.0)]) if *r > 0.0 => Ok(D(Distribution::Exponential(*r))),
            (Mean, [D(d)]) => plain(d.mean()),
            (Variance, [D(d)]) => plain(d.var()),
            (Cdf, [D(d), F(x, 0.0)]) => plain(d.cdf(*x)),
            (Pdf, [D(d), F(x, 0.0)]) => plain(d.density(*x)),
            (Mean, [Sample(e)]) => plain(e.mean),
            (Variance, [Sample(e)]) => plain(e.variance),
            (Error, [Sample(e)]) => plain((e.variance / e.count as f64).sqrt()),
            (Len, [Array(_, a)]) => Ok(Int(a.len() as i64)),
            (At, [Array(_, a), Int(i)]) => usize::try_from(*i)
                .ok()
                .and_then(|i| a.get(i))
                .cloned()
                .ok_or_else(|| crate::Error::new(s, "Array index out of bounds")),
            (Dot, [Array(_, a), Array(_, b)]) if a.len() == b.len() => {
                math::charge(&mut self.fuel, a.len() as u64, s)?;
                let mut sum = Value::float(0.0);
                for (x, y) in a.iter().zip(b.iter()) {
                    sum = binary(Op::Add, sum, binary(Op::Mul, x.clone(), y.clone(), s)?, s)?;
                }
                Ok(sum)
            }
            (
                VecAdd | Scale | Norm | Transpose | MatMul | MatVec | Solve | SymSimplify | SymDiff
                | SymEval,
                _,
            ) => math::evaluate(b, args, &mut self.fuel, s),
            _ => bad(
                s,
                format!("Invalid domain, dimensions, or unsupported derivative for {b:?}"),
            ),
        }
    }
}
