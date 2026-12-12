use crate::syntax::{Ast, Expr, ExprKind as E, Op, Span, Stmt, StmtKind as S, Ty};
use crate::vm::{self, Value};
use crate::{Error, Result};
use std::collections::{BTreeSet, HashMap, VecDeque};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    Pure,
    Random,
    Entry,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Builtin {
    Float,
    Exp,
    Log,
    Sqrt,
    Sin,
    Cos,
    Abs,
    Normal,
    Uniform,
    Bernoulli,
    Exponential,
    Mean,
    Variance,
    Error,
    Cdf,
    Pdf,
    Len,
    At,
    Dot,
    VecAdd,
    Scale,
    Norm,
    Transpose,
    MatMul,
    MatVec,
    Solve,
    SymSimplify,
    SymDiff,
    SymEval,
    Print,
    Assert,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Inst {
    Push(Value),
    Load(usize),
    Store(usize),
    Unary(Op),
    Binary(Op),
    Array(Ty, usize),
    Jump(usize),
    False(usize),
    Call(usize),
    Infer(usize),
    Grad(usize),
    Higher(Higher, usize),
    Draw,
    Builtin(Builtin, usize),
    Assert(&'static str),
    Drop,
    Return,
    Nop,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Higher {
    Rk4,
    Minimize,
    ParMap,
}
impl Higher {
    fn named(name: &str) -> Option<Self> {
        Some(match name {
            "rk4" => Self::Rk4,
            "minimize" => Self::Minimize,
            "par_map" => Self::ParMap,
            _ => return None,
        })
    }
    fn signature(self, callback: &Function, effect: Effect, s: Span) -> Result<(Vec<Ty>, Ty)> {
        use Ty::{Float, Int};
        let vector = Ty::Array(Box::new(Float));
        let wanted = if self == Self::Rk4 {
            vec![Float, Float]
        } else {
            vec![Float]
        };
        if callback.effect != Effect::Pure || callback.args != wanted || callback.returns != Float {
            return fail(
                s,
                format!(
                    "{self:?} requires a deterministic Float callback with {wanted:?} arguments"
                ),
            );
        }
        Ok(match self {
            Self::Rk4 => (vec![Float, Float, Float, Int], Float),
            Self::Minimize => (vec![Float, Float, Int], Float),
            Self::ParMap if effect == Effect::Entry => (vec![vector.clone(), Int], vector),
            Self::ParMap => return fail(s, "par_map is available only in entry code"),
        })
    }
}
#[derive(Clone, Debug)]
pub struct Function {
    pub name: String,
    pub args: Vec<Ty>,
    pub returns: Ty,
    pub effect: Effect,
    pub locals: Vec<Ty>,
    pub code: Vec<(Inst, Span)>,
}
#[derive(Clone, Debug)]
pub struct Program {
    pub functions: Vec<Function>,
    pub entry: usize,
}

fn fail<T>(span: Span, text: impl Into<String>) -> Result<T> {
    Err(Error::new(span, text))
}
fn expect(actual: Ty, wanted: &Ty, span: Span) -> Result<()> {
    if &actual == wanted {
        Ok(())
    } else {
        fail(span, format!("Expected {wanted:?}, found {actual:?}"))
    }
}
fn unary(op: Op, arg: Ty, s: Span) -> Result<Ty> {
    match (op, &arg) {
        (Op::Neg, Ty::Int | Ty::Float) | (Op::Not, Ty::Bool) => Ok(arg),
        _ => fail(s, "Invalid type for unary operator"),
    }
}
fn binary(op: Op, a: Ty, b: Ty, s: Span) -> Result<Ty> {
    if a != b {
        return fail(s, "Binary operands must have the same type");
    }
    match (op, &a) {
        (Op::Add | Op::Sub | Op::Mul | Op::Div | Op::Pow, Ty::Int | Ty::Float) => Ok(a),
        (Op::Lt | Op::Le | Op::Gt | Op::Ge, Ty::Int | Ty::Float)
        | (Op::Eq | Op::Ne, Ty::Int | Ty::Float | Ty::Bool | Ty::String) => Ok(Ty::Bool),
        _ => fail(s, "Invalid operand types for binary operator"),
    }
}
fn builtin(name: &str) -> Option<Builtin> {
    use Builtin::*;
    Some(match name {
        "Float" => Float,
        "exp" => Exp,
        "log" => Log,
        "sqrt" => Sqrt,
        "sin" => Sin,
        "cos" => Cos,
        "abs" => Abs,
        "Normal" => Normal,
        "Uniform" => Uniform,
        "Bernoulli" => Bernoulli,
        "Exponential" => Exponential,
        "expectation" => Mean,
        "variance" => Variance,
        "stderr" => Error,
        "cdf" => Cdf,
        "density" => Pdf,
        "len" => Len,
        "at" => At,
        "dot" => Dot,
        "vec_add" => VecAdd,
        "scale" => Scale,
        "norm" => Norm,
        "transpose" => Transpose,
        "matmul" => MatMul,
        "matvec" => MatVec,
        "solve" => Solve,
        "sym_simplify" => SymSimplify,
        "sym_diff" => SymDiff,
        "sym_eval" => SymEval,
        "print" => Print,
        "assert" => Assert,
        _ => return None,
    })
}
fn builtin_type(b: Builtin, args: &[Ty], effect: Effect, s: Span) -> Result<Ty> {
    use Builtin::*;
    use Ty::Float as F;
    use Ty::{Array, Bool, Dist, Int, Sample, Unit};
    let vector = Array(Box::new(F));
    let matrix = Array(Box::new(vector.clone()));
    let out = match (b, args) {
        (Float, [Int]) => F,
        (Exp | Log | Sqrt | Sin | Cos | Abs, [F]) => F,
        (Normal | Uniform, [F, F]) | (Bernoulli | Exponential, [F]) => Dist,
        (Mean | Variance, [Dist | Sample]) | (Error, [Sample]) | (Cdf | Pdf, [Dist, F]) => F,
        (Len, [Array(_)]) => Int,
        (At, [Array(t), Int]) => *t.clone(),
        (Dot, [Array(a), Array(b)]) if **a == F && **b == F => F,
        (VecAdd, [a, b]) if a == &vector && b == &vector => vector,
        (Scale, [F, a]) if a == &vector => vector,
        (Norm, [a]) if a == &vector => F,
        (Transpose, [a]) if a == &matrix => matrix,
        (MatMul, [a, b]) if a == &matrix && b == &matrix => matrix,
        (MatVec | Solve, [a, b]) if a == &matrix && b == &vector => vector,
        (SymSimplify | SymDiff, [Ty::String, Ty::String]) => Ty::String,
        (SymEval, [Ty::String, Ty::String, F]) => F,
        (Print, [_]) if effect == Effect::Entry => Unit,
        (Assert, [Bool]) => Unit,
        _ => {
            return fail(
                s,
                format!("Unsupported arguments or effect for {b:?}: {args:?}"),
            )
        }
    };
    Ok(out)
}
#[derive(Clone)]
struct Var {
    slot: usize,
    ty: Ty,
    mutable: bool,
}
struct Builder<'a> {
    function: Function,
    globals: &'a HashMap<String, usize>,
    signatures: &'a [Function],
    scopes: Vec<HashMap<String, Var>>,
    contracts: bool,
    ensures: &'a [Expr],
    result: Option<usize>,
}
impl<'a> Builder<'a> {
    fn new(f: Function, globals: &'a HashMap<String, usize>, signatures: &'a [Function]) -> Self {
        Self {
            function: f,
            globals,
            signatures,
            scopes: vec![HashMap::new()],
            contracts: false,
            ensures: &[],
            result: None,
        }
    }
    fn emit(&mut self, op: Inst, s: Span) -> usize {
        let index = self.function.code.len();
        self.function.code.push((op, s));
        index
    }
    fn patch(&mut self, at: usize) {
        let last = self.function.code.len();
        match &mut self.function.code[at].0 {
            Inst::Jump(n) | Inst::False(n) => *n = last,
            _ => unreachable!(),
        }
    }
    fn var(&self, name: &str, s: Span) -> Result<Var> {
        self.scopes
            .iter()
            .rev()
            .find_map(|scope| scope.get(name))
            .cloned()
            .ok_or_else(|| Error::new(s, format!("Unknown binding '{name}'")))
    }
    fn bind(&mut self, name: &str, ty: Ty, mutable: bool, s: Span) -> Result<usize> {
        if self.function.locals.len() >= 256 {
            return fail(s, "Local binding limit exceeded");
        }
        let scope = self.scopes.last_mut().unwrap();
        if scope.contains_key(name) || name == "result" {
            return fail(s, format!("Reserved or duplicate binding '{name}'"));
        }
        let slot = self.function.locals.len();
        self.function.locals.push(ty.clone());
        scope.insert(name.to_owned(), Var { slot, ty, mutable });
        Ok(slot)
    }
    fn effective(&self) -> Effect {
        if self.contracts {
            Effect::Pure
        } else {
            self.function.effect
        }
    }
    fn target(&self, name: &str, s: Span) -> Result<usize> {
        self.globals
            .get(name)
            .copied()
            .ok_or_else(|| Error::new(s, format!("Unknown function '{name}'")))
    }
    fn args(&mut self, args: &[Expr]) -> Result<Vec<Ty>> {
        args.iter().map(|e| self.expr(e)).collect()
    }
    fn expr(&mut self, x: &Expr) -> Result<Ty> {
        let s = x.1;
        let (op, ty) = match &x.0 {
            E::Int(n) => (Inst::Push(Value::Int(*n)), Ty::Int),
            E::Float(n) => (Inst::Push(Value::float(*n)), Ty::Float),
            E::Bool(b) => (Inst::Push(Value::Bool(*b)), Ty::Bool),
            E::Text(t) => (Inst::Push(Value::Text(t.clone())), Ty::String),
            E::Name(name) => {
                let v = self.var(name, s)?;
                (Inst::Load(v.slot), v.ty)
            }
            E::Unary(op, x) => (Inst::Unary(*op), unary(*op, self.expr(x)?, s)?),
            E::Binary(op, a, b) if matches!(op, Op::And | Op::Or) => {
                expect(self.expr(a)?, &Ty::Bool, a.1)?;
                let branch = self.emit(Inst::False(0), s);
                if *op == Op::Or {
                    self.emit(Inst::Push(Value::Bool(true)), s);
                    let jump = self.emit(Inst::Jump(0), s);
                    self.patch(branch);
                    expect(self.expr(b)?, &Ty::Bool, b.1)?;
                    self.patch(jump);
                } else {
                    expect(self.expr(b)?, &Ty::Bool, b.1)?;
                    let jump = self.emit(Inst::Jump(0), s);
                    self.patch(branch);
                    self.emit(Inst::Push(Value::Bool(false)), s);
                    self.patch(jump);
                }
                return Ok(Ty::Bool);
            }
            E::Binary(op, a, b) => {
                let left = self.expr(a)?;
                let right = self.expr(b)?;
                (Inst::Binary(*op), binary(*op, left, right, s)?)
            }
            E::Array(xs) => {
                let items = self.args(xs)?;
                let t = items
                    .first()
                    .ok_or_else(|| Error::new(s, "Empty arrays need a nonempty literal"))?
                    .clone();
                if !items.iter().all(|other| other == &t) {
                    return fail(s, "Array elements must share one type");
                }
                (Inst::Array(t.clone(), items.len()), Ty::Array(Box::new(t)))
            }
            E::Call(name, args) if name == "grad" => {
                let [Expr(E::Name(function), _), value] = args.as_slice() else {
                    return fail(s, "Use grad(function, Float)");
                };
                let id = self.target(function, s)?;
                let f = &self.signatures[id];
                if f.effect != Effect::Pure || f.args != [Ty::Float] || f.returns != Ty::Float {
                    return fail(s, "grad requires a deterministic fn(Float) -> Float");
                }
                expect(self.expr(value)?, &Ty::Float, value.1)?;
                (Inst::Grad(id), Ty::Float)
            }
            E::Call(name, args) if Higher::named(name).is_some() => {
                let higher = Higher::named(name).unwrap();
                let Some((Expr(E::Name(function), _), values)) = args.split_first() else {
                    return fail(
                        s,
                        format!("{name} requires a function name as its first argument"),
                    );
                };
                let id = self.target(function, s)?;
                let (expected, result) =
                    higher.signature(&self.signatures[id], self.effective(), s)?;
                if self.args(values)? != expected {
                    return fail(
                        s,
                        format!("Invalid argument types for {name}: expected {expected:?}"),
                    );
                }
                (Inst::Higher(higher, id), result)
            }
            E::Call(name, args) => {
                let types = self.args(args)?;
                if let Some(b) = builtin(name) {
                    (
                        Inst::Builtin(b, types.len()),
                        builtin_type(b, &types, self.effective(), s)?,
                    )
                } else {
                    let id = self.target(name, s)?;
                    let f = &self.signatures[id];
                    if f.args != types
                        || (f.effect == Effect::Random && self.effective() != Effect::Random)
                    {
                        return fail(
                            s,
                            format!("Invalid signature or stochastic call to '{name}'"),
                        );
                    }
                    (Inst::Call(id), f.returns.clone())
                }
            }
            E::Infer(name, args, count, seed) => {
                if self.effective() != Effect::Entry {
                    return fail(s, "infer is available only in entry code");
                }
                let id = self.target(name, s)?;
                let types = self.args(args)?;
                let f = &self.signatures[id];
                if f.effect != Effect::Random || f.returns != Ty::Float || f.args != types {
                    return fail(s, "infer requires a matching Float-valued model");
                }
                expect(self.expr(count)?, &Ty::Int, count.1)?;
                expect(self.expr(seed)?, &Ty::Int, seed.1)?;
                (Inst::Infer(id), Ty::Sample)
            }
        };
        self.emit(op, s);
        Ok(ty)
    }
    fn block(&mut self, statements: &[Stmt]) -> Result<bool> {
        self.scopes.push(HashMap::new());
        let end = self.statements(statements);
        self.scopes.pop();
        end
    }
    fn return_value(&mut self, s: Span) -> Result<()> {
        if !self.ensures.is_empty() {
            let slot = self.result.unwrap();
            self.emit(Inst::Store(slot), s);
            // Postconditions see only parameters and the result, regardless of local shadowing.
            let saved = std::mem::take(&mut self.scopes);
            let mut parameters = saved[0].clone();
            parameters.insert(
                "result".into(),
                Var {
                    slot,
                    ty: self.function.returns.clone(),
                    mutable: false,
                },
            );
            self.scopes = vec![parameters];
            self.contracts = true;
            for predicate in self.ensures {
                expect(self.expr(predicate)?, &Ty::Bool, predicate.1)?;
                self.emit(Inst::Assert("Postcondition failed"), predicate.1);
            }
            self.contracts = false;
            self.scopes = saved;
            self.emit(Inst::Load(slot), s);
        }
        self.emit(Inst::Return, s);
        Ok(())
    }
    fn statements(&mut self, statements: &[Stmt]) -> Result<bool> {
        let mut terminated = false;
        for Stmt(stmt, s) in statements {
            if terminated {
                return fail(*s, "Statement is unreachable after a guaranteed return");
            }
            match stmt {
                S::Let(name, annotation, mutable, sample, x) => {
                    let mut ty = self.expr(x)?;
                    if *sample {
                        if self.effective() != Effect::Random {
                            return fail(*s, "Sampling requires a model");
                        }
                        expect(ty, &Ty::Dist, *s)?;
                        self.emit(Inst::Draw, *s);
                        ty = Ty::Float;
                    }
                    if let Some(t) = annotation {
                        expect(ty.clone(), t, *s)?;
                    }
                    let slot = self.bind(name, ty, *mutable, *s)?;
                    self.emit(Inst::Store(slot), *s);
                }
                S::Assign(name, x) => {
                    let v = self.var(name, *s)?;
                    if !v.mutable {
                        return fail(*s, format!("Binding '{name}' is immutable"));
                    }
                    expect(self.expr(x)?, &v.ty, *s)?;
                    self.emit(Inst::Store(v.slot), *s);
                }
                S::Expression(x) => {
                    self.expr(x)?;
                    self.emit(Inst::Drop, *s);
                }
                S::If(x, yes, no) => {
                    expect(self.expr(x)?, &Ty::Bool, x.1)?;
                    let branch = self.emit(Inst::False(0), *s);
                    let left = self.block(yes)?;
                    let jump = (!left).then(|| self.emit(Inst::Jump(0), *s));
                    self.patch(branch);
                    let right = self.block(no)?;
                    if let Some(jump) = jump {
                        self.patch(jump);
                    }
                    terminated = left && right;
                }
                S::While(x, body) => {
                    let start = self.function.code.len();
                    expect(self.expr(x)?, &Ty::Bool, x.1)?;
                    let branch = self.emit(Inst::False(0), *s);
                    if !self.block(body)? {
                        self.emit(Inst::Jump(start), *s);
                    }
                    self.patch(branch);
                }
                S::Return(x) => {
                    if self.function.effect == Effect::Entry {
                        return fail(*s, "return is only valid inside functions");
                    }
                    let ty = if let Some(x) = x {
                        self.expr(x)?
                    } else {
                        self.emit(Inst::Push(Value::Unit), *s);
                        Ty::Unit
                    };
                    expect(ty, &self.function.returns, *s)?;
                    self.return_value(*s)?;
                    terminated = true;
                }
            }
        }
        Ok(terminated)
    }
}

pub fn lower(ast: &Ast) -> Result<Program> {
    let mut globals = HashMap::new();
    let mut signatures = Vec::new();
    for (i, f) in ast.functions.iter().enumerate() {
        if builtin(&f.name).is_some()
            || f.name == "grad"
            || Higher::named(&f.name).is_some()
            || globals.insert(f.name.clone(), i).is_some()
        {
            return fail(
                f.span,
                format!("Reserved or duplicate function '{}'", f.name),
            );
        }
        signatures.push(Function {
            name: f.name.clone(),
            args: f.args.iter().map(|a| a.1.clone()).collect(),
            returns: f.returns.clone(),
            effect: if f.stochastic {
                Effect::Random
            } else {
                Effect::Pure
            },
            locals: Vec::new(),
            code: Vec::new(),
        });
    }
    let mut functions = Vec::new();
    for (i, f) in ast.functions.iter().enumerate() {
        let mut b = Builder::new(signatures[i].clone(), &globals, &signatures);
        for (name, t) in &f.args {
            b.bind(name, t.clone(), false, f.span)?;
        }
        b.contracts = true;
        for x in &f.requires {
            expect(b.expr(x)?, &Ty::Bool, x.1)?;
            b.emit(Inst::Assert("Precondition failed"), x.1);
        }
        b.contracts = false;
        b.ensures = &f.ensures;
        if !f.ensures.is_empty() {
            b.result = Some(b.function.locals.len());
            b.function.locals.push(f.returns.clone());
        }
        if !b.block(&f.body)? {
            expect(Ty::Unit, &f.returns, f.span)?;
            b.emit(Inst::Push(Value::Unit), f.span);
            b.return_value(f.span)?;
        }
        functions.push(b.function);
    }
    let entry = functions.len();
    let mut main = Builder::new(
        Function {
            name: "<entry>".into(),
            args: vec![],
            returns: Ty::Unit,
            effect: Effect::Entry,
            locals: vec![],
            code: vec![],
        },
        &globals,
        &signatures,
    );
    main.statements(&ast.entry)?;
    main.emit(Inst::Push(Value::Unit), Span(0, 0));
    main.emit(Inst::Return, Span(0, 0));
    functions.push(main.function);
    Ok(Program { functions, entry })
}

pub fn verify(program: &Program) -> Result<()> {
    stack_map(program).map(|_| ())
}
pub fn stack_map(program: &Program) -> Result<Vec<Vec<Vec<Ty>>>> {
    let default = Span(0, 0);
    if program
        .functions
        .get(program.entry)
        .is_none_or(|f| f.effect != Effect::Entry || !f.args.is_empty() || f.returns != Ty::Unit)
    {
        return fail(default, "Invalid entry signature");
    }
    let mut maps = Vec::new();
    for (index, f) in program.functions.iter().enumerate() {
        if f.code.is_empty()
            || f.code.len() > 16000
            || f.locals.len() > 257
            || !f.locals.starts_with(&f.args)
            || (f.effect == Effect::Entry && index != program.entry)
        {
            return fail(default, "Invalid IR function signature or empty function");
        }
        type State = (Vec<Ty>, Vec<bool>);
        let mut seen: Vec<Option<State>> = vec![None; f.code.len()];
        seen[0] = Some((
            vec![],
            (0..f.locals.len()).map(|i| i < f.args.len()).collect(),
        ));
        let mut todo = VecDeque::from([0]);
        while let Some(pc) = todo.pop_front() {
            let (mut types, mut initialized) = seen[pc].clone().unwrap();
            let (op, s) = &f.code[pc];
            fn pop(stack: &mut Vec<Ty>, s: Span) -> Result<Ty> {
                stack
                    .pop()
                    .ok_or_else(|| Error::new(s, "IR operand stack underflow"))
            }
            fn args(stack: &mut Vec<Ty>, n: usize, s: Span) -> Result<Vec<Ty>> {
                let start = stack
                    .len()
                    .checked_sub(n)
                    .ok_or_else(|| Error::new(s, "IR operand stack underflow"))?;
                Ok(stack.split_off(start))
            }
            let mut successors = vec![pc + 1];
            match op {
                Inst::Push(v) => {
                    if !matches!(
                        v,
                        Value::Int(_) | Value::Bool(_) | Value::Text(_) | Value::Unit
                    ) && !matches!(v,Value::Float(x,d) if x.is_finite() && *d==0.0)
                    {
                        return fail(*s, "Invalid IR scalar constant");
                    }
                    types.push(v.ty());
                }
                Inst::Load(slot) => {
                    if initialized.get(*slot) != Some(&true) {
                        return fail(*s, "IR reads an undefined local");
                    }
                    types.push(f.locals[*slot].clone());
                }
                Inst::Store(slot) => {
                    let t = f
                        .locals
                        .get(*slot)
                        .ok_or_else(|| Error::new(*s, "Invalid local index"))?;
                    expect(pop(&mut types, *s)?, t, *s)?;
                    initialized[*slot] = true;
                }
                Inst::Unary(op) => {
                    let t = pop(&mut types, *s)?;
                    types.push(unary(*op, t, *s)?);
                }
                Inst::Binary(op) => {
                    let b = pop(&mut types, *s)?;
                    let a = pop(&mut types, *s)?;
                    types.push(binary(*op, a, b, *s)?);
                }
                Inst::Array(t, n) => {
                    for elem in args(&mut types, *n, *s)? {
                        expect(elem, t, *s)?;
                    }
                    types.push(Ty::Array(Box::new(t.clone())));
                }
                Inst::Jump(dst) => successors = vec![*dst],
                Inst::False(dst) => {
                    expect(pop(&mut types, *s)?, &Ty::Bool, *s)?;
                    successors.push(*dst);
                }
                Inst::Call(id) | Inst::Infer(id) | Inst::Grad(id) => {
                    let called = program
                        .functions
                        .get(*id)
                        .ok_or_else(|| Error::new(*s, "Invalid call target"))?;
                    match op {
                        Inst::Infer(_) => {
                            if f.effect != Effect::Entry
                                || called.effect != Effect::Random
                                || called.returns != Ty::Float
                            {
                                return fail(*s, "Invalid IR inference effects");
                            }
                            expect(pop(&mut types, *s)?, &Ty::Int, *s)?;
                            expect(pop(&mut types, *s)?, &Ty::Int, *s)?;
                        }
                        Inst::Grad(_) => {
                            if called.effect != Effect::Pure
                                || called.args != [Ty::Float]
                                || called.returns != Ty::Float
                            {
                                return fail(*s, "Invalid IR gradient target");
                            }
                        }
                        _ => {
                            if called.effect == Effect::Entry
                                || (called.effect == Effect::Random && f.effect != Effect::Random)
                            {
                                return fail(*s, "Invalid IR call effects");
                            }
                        }
                    }
                    if args(&mut types, called.args.len(), *s)? != called.args {
                        return fail(*s, "IR call argument mismatch");
                    }
                    types.push(if matches!(op, Inst::Infer(_)) {
                        Ty::Sample
                    } else {
                        called.returns.clone()
                    });
                }
                Inst::Draw => {
                    if f.effect != Effect::Random {
                        return fail(*s, "Invalid IR random effect");
                    }
                    expect(pop(&mut types, *s)?, &Ty::Dist, *s)?;
                    types.push(Ty::Float);
                }
                Inst::Higher(higher, id) => {
                    let callback = program
                        .functions
                        .get(*id)
                        .ok_or_else(|| Error::new(*s, "Invalid higher-order target"))?;
                    let (expected, result) = higher.signature(callback, f.effect, *s)?;
                    if args(&mut types, expected.len(), *s)? != expected {
                        return fail(*s, "IR higher-order argument mismatch");
                    }
                    types.push(result);
                }
                Inst::Builtin(b, n) => {
                    let a = args(&mut types, *n, *s)?;
                    types.push(builtin_type(*b, &a, f.effect, *s)?);
                }
                Inst::Assert(_) => expect(pop(&mut types, *s)?, &Ty::Bool, *s)?,
                Inst::Drop => {
                    pop(&mut types, *s)?;
                }
                Inst::Return => {
                    if types != [f.returns.clone()] {
                        return fail(*s, "IR return stack does not match signature");
                    }
                    successors.clear();
                }
                Inst::Nop => {}
            }
            if types.len() > 1024 {
                return fail(*s, "IR operand stack too deep");
            }
            for dst in successors {
                let state = seen
                    .get_mut(dst)
                    .ok_or_else(|| Error::new(*s, "IR control flow leaves the function"))?;
                if let Some((old_types, old_init)) = state {
                    if old_types != &types {
                        return fail(*s, "IR join has inconsistent stack types");
                    }
                    let mut changed = false;
                    for (old, new) in old_init.iter_mut().zip(&initialized) {
                        if *old && !new {
                            *old = false;
                            changed = true;
                        }
                    }
                    if changed {
                        todo.push_back(dst);
                    }
                } else {
                    *state = Some((types.clone(), initialized.clone()));
                    todo.push_back(dst);
                }
            }
        }
        if seen.iter().any(Option::is_none) {
            return fail(default, "Unreachable IR instruction");
        }
        maps.push(seen.into_iter().map(|state| state.unwrap().0).collect());
    }
    Ok(maps)
}

pub fn optimize(program: &mut Program) {
    for f in &mut program.functions {
        let targets: BTreeSet<_> = f
            .code
            .iter()
            .filter_map(|(op, _)| match op {
                Inst::Jump(n) | Inst::False(n) => Some(*n),
                _ => None,
            })
            .collect();
        let mut constants = HashMap::<usize, Value>::new();
        for i in 0..f.code.len() {
            if targets.contains(&i) {
                constants.clear();
            }
            if let Inst::Load(slot) = f.code[i].0 {
                if let Some(value) = constants.get(&slot) {
                    f.code[i].0 = Inst::Push(value.clone());
                }
            }
            if i >= 1 && !targets.contains(&i) {
                if let (Inst::Push(a), Inst::Unary(op)) = (&f.code[i - 1].0, &f.code[i].0) {
                    if let Ok(value) = vm::unary(*op, a.clone(), f.code[i].1) {
                        f.code[i - 1].0 = Inst::Nop;
                        f.code[i].0 = Inst::Push(value);
                    }
                }
            }
            if i >= 2 && !targets.contains(&i) && !targets.contains(&(i - 1)) {
                if let (Inst::Push(a), Inst::Push(b), Inst::Binary(op)) =
                    (&f.code[i - 2].0, &f.code[i - 1].0, &f.code[i].0)
                {
                    if let Ok(value) = vm::binary(*op, a.clone(), b.clone(), f.code[i].1) {
                        f.code[i - 2].0 = Inst::Nop;
                        f.code[i - 1].0 = Inst::Nop;
                        f.code[i].0 = Inst::Push(value);
                    }
                }
            }
            match f.code[i].0 {
                Inst::Store(slot) => {
                    if i > 0 && !targets.contains(&i) {
                        if let Inst::Push(v) = &f.code[i - 1].0 {
                            constants.insert(slot, v.clone());
                            continue;
                        }
                    }
                    constants.remove(&slot);
                }
                Inst::Drop
                    if i > 0
                        && !targets.contains(&i)
                        && matches!(f.code[i - 1].0, Inst::Push(_)) =>
                {
                    f.code[i - 1].0 = Inst::Nop;
                    f.code[i].0 = Inst::Nop;
                }
                Inst::Jump(_) | Inst::False(_) | Inst::Return => constants.clear(),
                _ => {}
            }
        }
    }
}

pub fn dump(program: &Program) -> String {
    use std::fmt::Write;
    let mut out = String::new();
    for f in &program.functions {
        writeln!(
            out,
            "{} {:?} {:?} -> {:?} locals {:?}",
            f.name, f.effect, f.args, f.returns, f.locals
        )
        .unwrap();
        for (i, (op, s)) in f.code.iter().enumerate() {
            writeln!(out, "  {i:04} {op:?}  @{}:{}", s.0, s.1).unwrap();
        }
    }
    out
}
pub fn cfg(program: &Program) -> String {
    use std::fmt::Write;
    let mut out = String::from("digraph aether {\n");
    for (function, f) in program.functions.iter().enumerate() {
        writeln!(
            out,
            "  subgraph cluster_{function} {{ label=\"{}\";",
            f.name
        )
        .unwrap();
        let mut starts = BTreeSet::from([0]);
        for (pc, (op, _)) in f.code.iter().enumerate() {
            match op {
                Inst::False(dst) | Inst::Jump(dst) => {
                    starts.insert(*dst);
                    if pc + 1 < f.code.len() {
                        starts.insert(pc + 1);
                    }
                }
                Inst::Return => {
                    if pc + 1 < f.code.len() {
                        starts.insert(pc + 1);
                    }
                }
                _ => {}
            }
        }
        let starts: Vec<_> = starts.into_iter().collect();
        for (i, pc) in starts.iter().copied().enumerate() {
            let end = starts.get(i + 1).copied().unwrap_or(f.code.len()) - 1;
            writeln!(out, "    f{function}n{pc} [label=\"{pc}..{end}\"];").unwrap();
            let edges = match f.code[end].0 {
                Inst::Jump(dst) => vec![dst],
                Inst::False(dst) => vec![end + 1, dst],
                Inst::Return => vec![],
                _ => vec![end + 1],
            };
            for dst in edges {
                writeln!(out, "    f{function}n{pc} -> f{function}n{dst};").unwrap();
            }
        }
        out.push_str("  }\n");
    }
    out.push_str("}\n");
    out
}
