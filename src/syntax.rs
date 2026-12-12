use crate::{Error, Result};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Span(pub usize, pub usize);
#[derive(Clone, Debug, PartialEq)]
pub enum Token {
    Word(String),
    Int(i64),
    Float(f64),
    Text(String),
    Symbol(&'static str),
    End,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Lexeme(pub Token, pub Span);

pub fn lex(source: &str) -> Result<Vec<Lexeme>> {
    let b = source.as_bytes();
    let mut i = 0;
    let mut tokens = Vec::new();
    while i < b.len() {
        let start = i;
        if b[i].is_ascii_whitespace() {
            i += 1;
            continue;
        }
        if b[i..].starts_with(b"//") {
            while i < b.len() && b[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        let token = if b[i].is_ascii_alphabetic() || b[i] == b'_' {
            i += 1;
            while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_') {
                i += 1;
            }
            Token::Word(source[start..i].to_owned())
        } else if b[i].is_ascii_digit() {
            let digits = |i: &mut usize| {
                while *i < b.len() && (b[*i].is_ascii_digit() || b[*i] == b'_') {
                    *i += 1;
                }
            };
            digits(&mut i);
            let mut float = false;
            if b.get(i) == Some(&b'.') {
                float = true;
                i += 1;
                digits(&mut i);
            }
            if matches!(b.get(i), Some(b'e' | b'E')) {
                float = true;
                i += 1;
                if matches!(b.get(i), Some(b'+' | b'-')) {
                    i += 1;
                }
                digits(&mut i);
            }
            let literal = &source[start..i];
            for (j, ch) in literal.as_bytes().iter().enumerate() {
                if *ch == b'_'
                    && (j == 0
                        || !literal.as_bytes()[j - 1].is_ascii_digit()
                        || !literal
                            .as_bytes()
                            .get(j + 1)
                            .is_some_and(u8::is_ascii_digit))
                {
                    return Err(Error::new(
                        Span(start, i),
                        "Numeric separators must occur between digits",
                    ));
                }
            }
            let raw = literal.replace('_', "");
            if float {
                let number = raw
                    .parse::<f64>()
                    .ok()
                    .filter(|x| x.is_finite())
                    .ok_or_else(|| {
                        Error::new(Span(start, i), "Invalid or non-finite float literal")
                    })?;
                Token::Float(number)
            } else {
                Token::Int(
                    raw.parse()
                        .map_err(|_| Error::new(Span(start, i), "Integer literal exceeds i64"))?,
                )
            }
        } else if b[i] == b'"' {
            i += 1;
            let mut content = String::new();
            loop {
                let c = source[i..]
                    .chars()
                    .next()
                    .ok_or_else(|| Error::new(Span(start, i), "Unterminated string"))?;
                i += c.len_utf8();
                match c {
                    '"' => break,
                    '\n' | '\r' => {
                        return Err(Error::new(Span(start, i), "Newline in string literal"))
                    }
                    '\\' => {
                        let code = source[i..]
                            .chars()
                            .next()
                            .ok_or_else(|| Error::new(Span(start, i), "Unterminated escape"))?;
                        i += code.len_utf8();
                        content.push(match code {
                            'n' => '\n',
                            't' => '\t',
                            '"' => '"',
                            '\\' => '\\',
                            _ => return Err(Error::new(Span(start, i), "Unknown string escape")),
                        });
                    }
                    _ => content.push(c),
                }
            }
            Token::Text(content)
        } else {
            const SYMBOLS: &[&str] = &[
                "->", "==", "!=", "<=", ">=", "&&", "||", "+", "-", "*", "/", "^", "!", "<", ">",
                "=", "~", "(", ")", "{", "}", "[", "]", ";", ",", ":",
            ];
            let symbol = SYMBOLS
                .iter()
                .find(|s| b[i..].starts_with(s.as_bytes()))
                .ok_or_else(|| {
                    Error::new(
                        Span(i, i + source[i..].chars().next().unwrap().len_utf8()),
                        "Unrecognized character",
                    )
                })?;
            i += symbol.len();
            Token::Symbol(symbol)
        };
        tokens.push(Lexeme(token, Span(start, i)));
        if tokens.len() > 200_000 {
            return Err(Error::new(Span(start, i), "Token limit exceeded"));
        }
    }
    tokens.push(Lexeme(Token::End, Span(i, i)));
    Ok(tokens)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ty {
    Int,
    Float,
    Bool,
    String,
    Unit,
    Array(Box<Ty>),
    Dist,
    Sample,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    Add,
    Sub,
    Mul,
    Div,
    Pow,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    And,
    Or,
    Neg,
    Not,
}
#[derive(Clone, Debug)]
pub struct Expr(pub ExprKind, pub Span);
#[derive(Clone, Debug)]
pub enum ExprKind {
    Int(i64),
    Float(f64),
    Text(String),
    Bool(bool),
    Name(String),
    Unary(Op, Box<Expr>),
    Binary(Op, Box<Expr>, Box<Expr>),
    Call(String, Vec<Expr>),
    Array(Vec<Expr>),
    Infer(String, Vec<Expr>, Box<Expr>, Box<Expr>),
}
#[derive(Clone, Debug)]
pub struct Stmt(pub StmtKind, pub Span);
#[derive(Clone, Debug)]
pub enum StmtKind {
    Let(String, Option<Ty>, bool, bool, Expr),
    Assign(String, Expr),
    If(Expr, Vec<Stmt>, Vec<Stmt>),
    While(Expr, Vec<Stmt>),
    Return(Option<Expr>),
    Expression(Expr),
}
#[derive(Clone, Debug)]
pub struct Function {
    pub name: String,
    pub stochastic: bool,
    pub args: Vec<(String, Ty)>,
    pub returns: Ty,
    pub requires: Vec<Expr>,
    pub ensures: Vec<Expr>,
    pub body: Vec<Stmt>,
    pub span: Span,
}
#[derive(Clone, Debug, Default)]
pub struct Ast {
    pub functions: Vec<Function>,
    pub entry: Vec<Stmt>,
}

pub fn parse(input: &str) -> Result<Ast> {
    let mut parser = Parser {
        tokens: lex(input)?,
        index: 0,
        depth: 0,
    };
    let mut ast = Ast::default();
    while parser.current().0 != Token::End {
        if parser.is("fn") || parser.is("model") {
            ast.functions.push(parser.function()?);
        } else {
            ast.entry.push(parser.statement()?);
        }
    }
    Ok(ast)
}
struct Parser {
    tokens: Vec<Lexeme>,
    index: usize,
    depth: usize,
}
impl Parser {
    fn current(&self) -> &Lexeme {
        &self.tokens[self.index]
    }
    fn next(&mut self) -> Lexeme {
        let token = self.current().clone();
        if token.0 != Token::End {
            self.index += 1;
        }
        token
    }
    fn is(&self, word: &str) -> bool {
        match &self.current().0 {
            Token::Word(w) => w == word,
            Token::Symbol(w) => *w == word,
            _ => false,
        }
    }
    fn eat(&mut self, word: &str) -> bool {
        if self.is(word) {
            self.next();
            true
        } else {
            false
        }
    }
    fn need(&mut self, word: &str) -> Result<Span> {
        if self.is(word) {
            Ok(self.next().1)
        } else {
            Err(self.error(format!("Expected '{word}'")))
        }
    }
    fn error(&self, text: impl Into<String>) -> Error {
        Error::new(self.current().1, text)
    }
    fn nested<T>(&mut self, parse: impl FnOnce(&mut Self) -> Result<T>) -> Result<T> {
        if self.depth >= 128 {
            return Err(self.error("Syntax nesting limit exceeded"));
        }
        self.depth += 1;
        let value = parse(self);
        self.depth -= 1;
        value
    }
    fn name(&mut self) -> Result<String> {
        let Lexeme(token, span) = self.next();
        if let Token::Word(word) = token {
            if ![
                "fn", "model", "if", "else", "while", "let", "var", "return", "true", "false",
                "requires", "ensures", "infer", "using", "import",
            ]
            .contains(&word.as_str())
            {
                return Ok(word);
            }
        }
        Err(Error::new(span, "Expected an identifier"))
    }
    fn ty(&mut self) -> Result<Ty> {
        self.nested(|p| {
            let span = p.current().1;
            match p.name()?.as_str() {
                "Int" => Ok(Ty::Int),
                "Float" | "Real" => Ok(Ty::Float),
                "Bool" => Ok(Ty::Bool),
                "String" => Ok(Ty::String),
                "Unit" => Ok(Ty::Unit),
                "Vector" => Ok(Ty::Array(Box::new(Ty::Float))),
                "Matrix" => Ok(Ty::Array(Box::new(Ty::Array(Box::new(Ty::Float))))),
                name @ ("Array" | "Distribution" | "Sample") => {
                    p.need("<")?;
                    let inner = p.ty()?;
                    p.need(">")?;
                    if name == "Array" {
                        Ok(Ty::Array(Box::new(inner)))
                    } else if inner != Ty::Float {
                        Err(Error::new(
                            span,
                            "Only Float-valued probability types are supported",
                        ))
                    } else if name == "Sample" {
                        Ok(Ty::Sample)
                    } else {
                        Ok(Ty::Dist)
                    }
                }
                other => Err(Error::new(span, format!("Unknown type {other}"))),
            }
        })
    }
    fn function(&mut self) -> Result<Function> {
        let start = self.current().1 .0;
        let stochastic = self.eat("model");
        if !stochastic {
            self.need("fn")?;
        }
        let name = self.name()?;
        self.need("(")?;
        let mut args = Vec::new();
        if !self.eat(")") {
            loop {
                let arg = self.name()?;
                self.need(":")?;
                args.push((arg, self.ty()?));
                if self.eat(")") {
                    break;
                }
                self.need(",")?;
            }
        }
        self.need("->")?;
        let returns = self.ty()?;
        let mut requires = Vec::new();
        let mut ensures = Vec::new();
        loop {
            if self.eat("requires") {
                requires.push(self.expr(0)?);
            } else if self.eat("ensures") {
                ensures.push(self.expr(0)?);
            } else {
                break;
            }
        }
        let body = self.block()?;
        Ok(Function {
            name,
            stochastic,
            args,
            returns,
            requires,
            ensures,
            body,
            span: Span(start, self.tokens[self.index - 1].1 .1),
        })
    }
    fn block(&mut self) -> Result<Vec<Stmt>> {
        self.nested(|p| {
            p.need("{")?;
            let mut statements = Vec::new();
            while !p.eat("}") {
                if p.current().0 == Token::End {
                    return Err(p.error("Expected '}'"));
                }
                statements.push(p.statement()?);
            }
            Ok(statements)
        })
    }
    fn statement(&mut self) -> Result<Stmt> {
        let start = self.current().1 .0;
        use StmtKind::*;
        let result = if self.is("let") || self.is("var") {
            let mutable = self.eat("var");
            if !mutable {
                self.need("let")?;
            }
            let name = self.name()?;
            let annotation = if self.eat(":") {
                Some(self.ty()?)
            } else {
                None
            };
            let sample = self.eat("~");
            if !sample {
                self.need("=")?;
            }
            let expr = self.expr(0)?;
            self.need(";")?;
            Let(name, annotation, mutable, sample, expr)
        } else if self.eat("if") {
            let condition = self.expr(0)?;
            let positive = self.block()?;
            let negative = if self.eat("else") {
                self.block()?
            } else {
                Vec::new()
            };
            If(condition, positive, negative)
        } else if self.eat("while") {
            let condition = self.expr(0)?;
            While(condition, self.block()?)
        } else if self.eat("return") {
            let expr = if self.is(";") {
                None
            } else {
                Some(self.expr(0)?)
            };
            self.need(";")?;
            Return(expr)
        } else if matches!(self.current().0, Token::Word(_))
            && self
                .tokens
                .get(self.index + 1)
                .is_some_and(|x| x.0 == Token::Symbol("="))
        {
            let name = self.name()?;
            self.need("=")?;
            let expr = self.expr(0)?;
            self.need(";")?;
            Assign(name, expr)
        } else {
            let expr = self.expr(0)?;
            self.need(";")?;
            Expression(expr)
        };
        Ok(Stmt(result, Span(start, self.tokens[self.index - 1].1 .1)))
    }
    fn list(&mut self, end: &str) -> Result<Vec<Expr>> {
        let mut result = Vec::new();
        if !self.eat(end) {
            loop {
                result.push(self.expr(0)?);
                if self.eat(end) {
                    break;
                }
                self.need(",")?;
            }
        }
        Ok(result)
    }
    fn atom(&mut self) -> Result<Expr> {
        let Lexeme(token, span) = self.next();
        use ExprKind::*;
        let e = match token {
            Token::Int(n) => Int(n),
            Token::Float(x) => Float(x),
            Token::Text(s) => Text(s),
            Token::Symbol("-") => Unary(Op::Neg, Box::new(self.expr(13)?)),
            Token::Symbol("!") => Unary(Op::Not, Box::new(self.expr(13)?)),
            Token::Symbol("(") => {
                let x = self.expr(0)?;
                self.need(")")?;
                return Ok(x);
            }
            Token::Symbol("[") => Array(self.list("]")?),
            Token::Word(w) if w == "true" || w == "false" => Bool(w == "true"),
            Token::Word(w) if w == "infer" => {
                let target = self.name()?;
                self.need("(")?;
                let args = self.list(")")?;
                self.need("using")?;
                self.need("MonteCarlo")?;
                self.need("{")?;
                self.need("samples")?;
                self.need(":")?;
                let count = self.expr(0)?;
                self.need(",")?;
                self.need("seed")?;
                self.need(":")?;
                let seed = self.expr(0)?;
                self.need("}")?;
                Infer(target, args, Box::new(count), Box::new(seed))
            }
            Token::Word(w)
                if ![
                    "fn", "model", "if", "else", "while", "let", "var", "return", "requires",
                    "ensures", "using",
                ]
                .contains(&w.as_str()) =>
            {
                if self.eat("(") {
                    Call(w, self.list(")")?)
                } else {
                    Name(w)
                }
            }
            _ => return Err(Error::new(span, "Expected an expression")),
        };
        Ok(Expr(e, Span(span.0, self.tokens[self.index - 1].1 .1)))
    }
    fn expr(&mut self, min: u8) -> Result<Expr> {
        self.nested(|p| {
            let mut left = p.atom()?;
            let mut chain = 0;
            loop {
                let (op, priority) = match p.current().0 {
                    Token::Symbol("||") => (Op::Or, 1),
                    Token::Symbol("&&") => (Op::And, 3),
                    Token::Symbol("==") => (Op::Eq, 5),
                    Token::Symbol("!=") => (Op::Ne, 5),
                    Token::Symbol("<") => (Op::Lt, 7),
                    Token::Symbol("<=") => (Op::Le, 7),
                    Token::Symbol(">") => (Op::Gt, 7),
                    Token::Symbol(">=") => (Op::Ge, 7),
                    Token::Symbol("+") => (Op::Add, 9),
                    Token::Symbol("-") => (Op::Sub, 9),
                    Token::Symbol("*") => (Op::Mul, 11),
                    Token::Symbol("/") => (Op::Div, 11),
                    Token::Symbol("^") => (Op::Pow, 14),
                    _ => break,
                };
                if priority < min {
                    break;
                }
                chain += 1;
                if chain > 128 {
                    return Err(p.error("Expression chain limit exceeded"));
                }
                p.next();
                let right = p.expr(if op == Op::Pow {
                    priority
                } else {
                    priority + 1
                })?;
                let span = Span(left.1 .0, right.1 .1);
                left = Expr(ExprKind::Binary(op, Box::new(left), Box::new(right)), span);
            }
            Ok(left)
        })
    }
}
