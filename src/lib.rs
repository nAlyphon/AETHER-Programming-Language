pub mod contracts;
pub mod ir;
pub mod math;
pub mod native;
pub mod project;
pub mod syntax;
pub mod vm;

use std::fmt;
use syntax::Span;

#[derive(Clone, Debug)]
pub struct Error {
    pub span: Span,
    pub message: String,
}
impl Error {
    pub fn new(span: Span, message: impl Into<String>) -> Self {
        Self {
            span,
            message: message.into(),
        }
    }
    pub fn diagnostic(&self, source: &str) -> String {
        let end = self.span.0.min(source.len());
        let index = (0..=end)
            .rev()
            .find(|&i| source.is_char_boundary(i))
            .unwrap_or(0);
        let left = &source[..index];
        let line = left.bytes().filter(|&b| b == b'\n').count() + 1;
        let prefix = left.rsplit('\n').next().unwrap_or("");
        let column = prefix.chars().count() + 1;
        let suffix = source[index..]
            .split('\n')
            .next()
            .unwrap_or("")
            .trim_end_matches('\r');
        format!(
            "{line}:{column}: {}\n  {prefix}{suffix}\n  {}^",
            self.message,
            prefix
                .chars()
                .map(|c| if c == '\t' { '\t' } else { ' ' })
                .collect::<String>()
        )
    }
}
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.message)
    }
}
impl std::error::Error for Error {}
pub type Result<T> = std::result::Result<T, Error>;

pub fn compile(source: &str, optimize: bool) -> Result<ir::Program> {
    let ast = syntax::parse(source)?;
    let mut program = ir::lower(&ast)?;
    ir::verify(&program)?;
    if optimize {
        ir::optimize(&mut program);
        ir::verify(&program)?;
    }
    Ok(program)
}

pub fn run(source: &str, optimize: bool, fuel: u64) -> Result<Vec<String>> {
    vm::execute(&compile(source, optimize)?, fuel, false).map(|result| result.output)
}
