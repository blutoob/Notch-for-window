//! Offline arithmetic used by the Ask box when an expression ends in '='.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MathError {
    InvalidNumber,
    ExpectedOperand,
    UnexpectedToken,
    MissingParenthesis,
    DivideByZero,
    OutOfRange,
    TooComplex,
}

pub fn evaluate(input: &str) -> Result<Option<f64>, MathError> {
    let Some(expr) = input.trim_end().strip_suffix('=') else {
        return Ok(None);
    };
    if expr.len() > 4096 {
        return Err(MathError::TooComplex);
    }
    let normalized = expr
        .replace('×', "*")
        .replace('÷', "/")
        .replace('−', "-")
        .replace(',', ".");
    let mut p = Parser {
        bytes: normalized.as_bytes(),
        pos: 0,
    };
    let result = p.expression(0)?;
    if p.peek().is_some() {
        return Err(MathError::UnexpectedToken);
    }
    Ok(Some(result))
}

struct Parser<'a> {
    bytes: &'a [u8],
    pos: usize,
}
impl Parser<'_> {
    fn raw(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }
    fn peek(&mut self) -> Option<u8> {
        while self.raw().is_some_and(|b| b.is_ascii_whitespace()) {
            self.pos += 1;
        }
        self.raw()
    }
    fn expression(&mut self, depth: u8) -> Result<f64, MathError> {
        let mut value = self.product(depth)?;
        while let Some(op @ (b'+' | b'-')) = self.peek() {
            self.pos += 1;
            let rhs = self.product(depth)?;
            value = finite(if op == b'+' { value + rhs } else { value - rhs })?;
        }
        Ok(value)
    }
    fn product(&mut self, depth: u8) -> Result<f64, MathError> {
        let mut value = self.atom(depth)?;
        while let Some(op @ (b'*' | b'/')) = self.peek() {
            self.pos += 1;
            let rhs = self.atom(depth)?;
            if op == b'/' && rhs == 0.0 {
                return Err(MathError::DivideByZero);
            }
            let next = finite(if op == b'*' { value * rhs } else { value / rhs })?;
            if next == 0.0 && value != 0.0 && rhs != 0.0 {
                return Err(MathError::OutOfRange);
            }
            value = next;
        }
        Ok(value)
    }
    fn atom(&mut self, depth: u8) -> Result<f64, MathError> {
        let mut negative = false;
        while let Some(sign @ (b'+' | b'-')) = self.peek() {
            self.pos += 1;
            negative ^= sign == b'-';
        }
        let value = if self.peek() == Some(b'(') {
            if depth >= 32 {
                return Err(MathError::TooComplex);
            }
            self.pos += 1;
            let n = self.expression(depth + 1)?;
            if self.peek() != Some(b')') {
                return Err(MathError::MissingParenthesis);
            }
            self.pos += 1;
            n
        } else {
            self.number()?
        };
        Ok(if negative { -value } else { value })
    }
    fn number(&mut self) -> Result<f64, MathError> {
        let start = self.pos;
        while self.raw().is_some_and(|b| b.is_ascii_digit() || b == b'.') {
            self.pos += 1;
        }
        if self.pos == start {
            return Err(MathError::ExpectedOperand);
        }
        if matches!(self.raw(), Some(b'e' | b'E')) {
            self.pos += 1;
            if matches!(self.raw(), Some(b'+' | b'-')) {
                self.pos += 1;
            }
            while self.raw().is_some_and(|b| b.is_ascii_digit()) {
                self.pos += 1;
            }
        }
        let literal = std::str::from_utf8(&self.bytes[start..self.pos])
            .map_err(|_| MathError::InvalidNumber)?;
        let value = finite(literal.parse().map_err(|_| MathError::InvalidNumber)?)?;
        let mantissa = literal.split(['e', 'E']).next().unwrap_or_default();
        if value == 0.0 && mantissa.bytes().any(|b| matches!(b, b'1'..=b'9')) {
            return Err(MathError::OutOfRange);
        }
        Ok(value)
    }
}
fn finite(n: f64) -> Result<f64, MathError> {
    if n.is_finite() {
        Ok(n)
    } else {
        Err(MathError::OutOfRange)
    }
}
