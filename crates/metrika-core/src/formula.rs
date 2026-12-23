use rust_decimal::Decimal;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum FormulaError {
    #[error("empty formula")]
    Empty,
    #[error("unexpected token '{0}' at byte {1}")]
    UnexpectedToken(String, usize),
    #[error("unmatched parenthesis")]
    UnmatchedParen,
    #[error("division by zero")]
    DivisionByZero,
    #[error("unknown function '{0}'")]
    UnknownFunction(String),
    #[error("invalid argument count for '{0}'")]
    InvalidArgs(String),
    #[error("numeric overflow or invalid domain in '{0}'")]
    MathDomain(String),
}

#[derive(Debug, Clone, PartialEq)]
enum Token {
    Num(f64),
    Ident(String),
    Plus,
    Minus,
    Star,
    Slash,
    Caret,
    LParen,
    RParen,
    Comma,
}

fn tokenize(input: &str) -> Result<Vec<Token>, FormulaError> {
    // Support Swiss decimal comma when digit,digit appears outside function arg separators.
    // Specifically: replace comma between digits ONLY if not inside a multi-arg function call,
    // or more reliably: replace `,` with `.` when preceded AND followed by ASCII digits and no `;` is used.
    // Construction formulas in Switzerland use `;` for function args or `,` as decimal separator (`12,5*3,2`).
    let normalized = normalize_swiss_decimals(input);
    let bytes = normalized.as_bytes();
    let mut tokens = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if b.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        if b.is_ascii_digit() || b == b'.' {
            let start = i;
            while i < bytes.len() && (bytes[i].is_ascii_digit() || bytes[i] == b'.') {
                i += 1;
            }
            let s = &normalized[start..i];
            let v: f64 = s
                .parse()
                .map_err(|_| FormulaError::UnexpectedToken(s.to_string(), start))?;
            tokens.push(Token::Num(v));
            continue;
        }
        if b.is_ascii_alphabetic() || b == b'_' {
            let start = i;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            tokens.push(Token::Ident(normalized[start..i].to_uppercase()));
            continue;
        }
        match b {
            b'+' => tokens.push(Token::Plus),
            b'-' => tokens.push(Token::Minus),
            b'*' | b'x' | b'X' => tokens.push(Token::Star),
            b'/' | b':' => tokens.push(Token::Slash),
            b'^' => tokens.push(Token::Caret),
            b'(' | b'[' => tokens.push(Token::LParen),
            b')' | b']' => tokens.push(Token::RParen),
            b';' | b',' => tokens.push(Token::Comma),
            _ => {
                return Err(FormulaError::UnexpectedToken(
                    (b as char).to_string(),
                    i,
                ))
            }
        }
        i += 1;
    }
    Ok(tokens)
}

fn normalize_swiss_decimals(input: &str) -> String {
    let chars: Vec<char> = input.chars().collect();
    let mut out = String::with_capacity(input.len());
    for i in 0..chars.len() {
        let c = chars[i];
        if c == ',' {
            let prev_digit = i > 0 && chars[i - 1].is_ascii_digit();
            let next_digit = i + 1 < chars.len() && chars[i + 1].is_ascii_digit();
            if prev_digit && next_digit {
                out.push('.');
                continue;
            }
        }
        // Ignore Swiss thousand apostrophe 1'250.50 -> 1250.50
        if c == '\'' {
            let prev_digit = i > 0 && chars[i - 1].is_ascii_digit();
            let next_digit = i + 1 < chars.len() && chars[i + 1].is_ascii_digit();
            if prev_digit && next_digit {
                continue;
            }
        }
        out.push(c);
    }
    out
}

struct Parser {
    tokens: Vec<Token>,
    pos: usize,
}

impl Parser {
    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.pos)
    }

    fn next(&mut self) -> Option<Token> {
        if self.pos < self.tokens.len() {
            let t = self.tokens[self.pos].clone();
            self.pos += 1;
            Some(t)
        } else {
            None
        }
    }

    fn parse_expr(&mut self) -> Result<f64, FormulaError> {
        let mut left = self.parse_term()?;
        while let Some(tok) = self.peek() {
            match tok {
                Token::Plus => {
                    self.next();
                    left += self.parse_term()?;
                }
                Token::Minus => {
                    self.next();
                    left -= self.parse_term()?;
                }
                _ => break,
            }
        }
        Ok(left)
    }

    fn parse_term(&mut self) -> Result<f64, FormulaError> {
        let mut left = self.parse_power()?;
        while let Some(tok) = self.peek() {
            match tok {
                Token::Star => {
                    self.next();
                    left *= self.parse_power()?;
                }
                Token::Slash => {
                    self.next();
                    let right = self.parse_power()?;
                    if right.abs() < 1e-15 {
                        return Err(FormulaError::DivisionByZero);
                    }
                    left /= right;
                }
                _ => break,
            }
        }
        Ok(left)
    }

    fn parse_power(&mut self) -> Result<f64, FormulaError> {
        let base = self.parse_unary()?;
        if matches!(self.peek(), Some(Token::Caret)) {
            self.next();
            let exp = self.parse_power()?;
            let res = base.powf(exp);
            if !res.is_finite() {
                return Err(FormulaError::MathDomain("pow".into()));
            }
            return Ok(res);
        }
        Ok(base)
    }

    fn parse_unary(&mut self) -> Result<f64, FormulaError> {
        match self.peek() {
            Some(Token::Plus) => {
                self.next();
                self.parse_unary()
            }
            Some(Token::Minus) => {
                self.next();
                Ok(-self.parse_unary()?)
            }
            _ => self.parse_primary(),
        }
    }

    fn parse_primary(&mut self) -> Result<f64, FormulaError> {
        match self.next() {
            Some(Token::Num(v)) => Ok(v),
            Some(Token::LParen) => {
                let v = self.parse_expr()?;
                if !matches!(self.next(), Some(Token::RParen)) {
                    return Err(FormulaError::UnmatchedParen);
                }
                Ok(v)
            }
            Some(Token::Ident(name)) => {
                if name == "PI" {
                    return Ok(std::f64::consts::PI);
                }
                if !matches!(self.peek(), Some(Token::LParen)) {
                    return Err(FormulaError::UnknownFunction(name));
                }
                self.next(); // consume '('
                let mut args = Vec::new();
                if !matches!(self.peek(), Some(Token::RParen)) {
                    loop {
                        args.push(self.parse_expr()?);
                        if matches!(self.peek(), Some(Token::Comma)) {
                            self.next();
                        } else {
                            break;
                        }
                    }
                }
                if !matches!(self.next(), Some(Token::RParen)) {
                    return Err(FormulaError::UnmatchedParen);
                }
                eval_fn(&name, &args)
            }
            other => Err(FormulaError::UnexpectedToken(
                format!("{other:?}"),
                self.pos,
            )),
        }
    }
}

fn eval_fn(name: &str, args: &[f64]) -> Result<f64, FormulaError> {
    match name {
        "SQRT" => {
            if args.len() != 1 {
                return Err(FormulaError::InvalidArgs(name.into()));
            }
            if args[0] < 0.0 {
                return Err(FormulaError::MathDomain(name.into()));
            }
            Ok(args[0].sqrt())
        }
        "ABS" => {
            if args.len() != 1 {
                return Err(FormulaError::InvalidArgs(name.into()));
            }
            Ok(args[0].abs())
        }
        "SIN" => {
            if args.len() != 1 {
                return Err(FormulaError::InvalidArgs(name.into()));
            }
            Ok(args[0].to_radians().sin())
        }
        "COS" => {
            if args.len() != 1 {
                return Err(FormulaError::InvalidArgs(name.into()));
            }
            Ok(args[0].to_radians().cos())
        }
        "TAN" => {
            if args.len() != 1 {
                return Err(FormulaError::InvalidArgs(name.into()));
            }
            Ok(args[0].to_radians().tan())
        }
        "ROUND" => {
            if args.is_empty() || args.len() > 2 {
                return Err(FormulaError::InvalidArgs(name.into()));
            }
            let digits = if args.len() == 2 { args[1] as i32 } else { 0 };
            let factor = 10f64.powi(digits);
            Ok((args[0] * factor).round() / factor)
        }
        "MIN" => {
            if args.is_empty() {
                return Err(FormulaError::InvalidArgs(name.into()));
            }
            Ok(args.iter().copied().fold(f64::INFINITY, f64::min))
        }
        "MAX" => {
            if args.is_empty() {
                return Err(FormulaError::InvalidArgs(name.into()));
            }
            Ok(args.iter().copied().fold(f64::NEG_INFINITY, f64::max))
        }
        _ => Err(FormulaError::UnknownFunction(name.into())),
    }
}

/// Evaluate a Swiss construction measurement formula (e.g. `80+30-10`, `12,5 * 3,4 / 2`, `SQRT(16)*3`)
/// returning a `Decimal` rounded to 3 decimal places (standard SIA 451 quantity precision).
pub fn eval_formula(expr: &str) -> Result<Decimal, FormulaError> {
    let trimmed = expr.trim();
    if trimmed.is_empty() {
        return Err(FormulaError::Empty);
    }
    let tokens = tokenize(trimmed)?;
    if tokens.is_empty() {
        return Err(FormulaError::Empty);
    }
    let mut parser = Parser { tokens, pos: 0 };
    let val = parser.parse_expr()?;
    if parser.pos != parser.tokens.len() {
        return Err(FormulaError::UnexpectedToken(
            format!("{:?}", parser.tokens[parser.pos]),
            parser.pos,
        ));
    }
    if !val.is_finite() {
        return Err(FormulaError::MathDomain(trimmed.into()));
    }
    let dec = Decimal::from_f64_retain(val)
        .ok_or_else(|| FormulaError::MathDomain(trimmed.into()))?;
    Ok(dec.round_dp(3))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;

    #[test]
    fn test_sum_formula() {
        assert_eq!(eval_formula("80+30-10").unwrap(), dec!(100.000));
        assert_eq!(eval_formula("91").unwrap(), dec!(91.000));
    }

    #[test]
    fn test_swiss_decimals_and_geometry() {
        assert_eq!(eval_formula("(12,5 + 3,5) * 2,5").unwrap(), dec!(40.000));
        assert_eq!(eval_formula("1'250.50 + 0.50").unwrap(), dec!(1251.000));
        assert_eq!(eval_formula("SQRT(16) * 3").unwrap(), dec!(12.000));
        assert_eq!(eval_formula("PI * 2^2").unwrap(), dec!(12.566));
    }

    #[test]
    fn test_div_by_zero_rejected() {
        assert!(matches!(eval_formula("10 / 0"), Err(FormulaError::DivisionByZero)));
    }
}
