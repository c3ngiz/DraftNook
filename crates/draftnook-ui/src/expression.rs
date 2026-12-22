//! Simple math for number fields, such as `120 / 2` or `(8 + 4) * 3`.

/// More brackets than this inside each other are refused, because every level uses
/// some of the limited call stack.
const MAX_DEPTH: usize = 32;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExpressionError {
    /// The text ends where a number is missing. An empty text does too.
    UnexpectedEnd,
    UnexpectedCharacter(char),
    DivisionByZero,
    TooLarge,
    TooDeep,
}

/// Calculates `+ - * /` with brackets. The decimal separator is a point or a comma.
pub fn evaluate(text: &str) -> Result<f64, ExpressionError> {
    let mut parser = Parser {
        rest: text.trim(),
        depth: 0,
    };
    let value = parser.sum()?;
    match parser.peek() {
        Some(character) => Err(ExpressionError::UnexpectedCharacter(character)),
        None if value.is_finite() => Ok(value),
        None => Err(ExpressionError::TooLarge),
    }
}

/// Reads the text from left to right. There is one function per priority, and each
/// calls the one that binds tighter: sum, product, factor.
struct Parser<'a> {
    rest: &'a str,
    depth: usize,
}

impl Parser<'_> {
    fn peek(&self) -> Option<char> {
        self.rest.chars().next()
    }

    /// Skips the character and the spaces after it if it comes next.
    fn take(&mut self, expected: char) -> bool {
        match self.rest.strip_prefix(expected) {
            Some(rest) => {
                self.rest = rest.trim_start();
                true
            }
            None => false,
        }
    }

    fn sum(&mut self) -> Result<f64, ExpressionError> {
        let mut value = self.product()?;
        loop {
            if self.take('+') {
                value += self.product()?;
            } else if self.take('-') {
                value -= self.product()?;
            } else {
                return Ok(value);
            }
        }
    }

    fn product(&mut self) -> Result<f64, ExpressionError> {
        let mut value = self.factor()?;
        loop {
            if self.take('*') {
                value *= self.factor()?;
            } else if self.take('/') {
                let divisor = self.factor()?;
                if divisor == 0.0 {
                    return Err(ExpressionError::DivisionByZero);
                }
                value /= divisor;
            } else {
                return Ok(value);
            }
        }
    }

    fn factor(&mut self) -> Result<f64, ExpressionError> {
        let mut sign = 1.0;
        while self.take('-') {
            sign = -sign;
        }
        if !self.take('(') {
            return Ok(sign * self.number()?);
        }
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return Err(ExpressionError::TooDeep);
        }
        let value = self.sum()?;
        if !self.take(')') {
            return Err(self.unexpected());
        }
        self.depth -= 1;
        Ok(sign * value)
    }

    fn number(&mut self) -> Result<f64, ExpressionError> {
        let is_part = |character: char| character.is_ascii_digit() || ".,".contains(character);
        let end = self
            .rest
            .find(|character| !is_part(character))
            .unwrap_or(self.rest.len());
        let (digits, rest) = self.rest.split_at(end);
        // Refuses a missing number, `.` alone and more than one separator.
        let number = digits
            .replace(',', ".")
            .parse()
            .map_err(|_| self.unexpected())?;
        self.rest = rest.trim_start();
        Ok(number)
    }

    fn unexpected(&self) -> ExpressionError {
        self.peek().map_or(
            ExpressionError::UnexpectedEnd,
            ExpressionError::UnexpectedCharacter,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calculates() {
        let cases = [
            ("120", 120.0),
            ("  7  ", 7.0),
            ("120/2", 60.0),
            ("2 + 3 * 4", 14.0),
            ("(2 + 3) * 4", 20.0),
            ("10 - 4 - 3", 3.0),
            ("100 / 10 / 2", 5.0),
            ("-5 + 2", -3.0),
            ("3 * -2", -6.0),
            ("-(1 + 2)", -3.0),
            ("1,5", 1.5),
            ("1.5 + .5", 2.0),
        ];
        for (text, expected) in cases {
            assert_eq!(evaluate(text), Ok(expected), "{text}");
        }
    }

    #[test]
    fn refuses_what_it_cannot_calculate() {
        use ExpressionError::*;
        let huge = "9".repeat(400);
        let cases = [
            ("", UnexpectedEnd),
            ("  ", UnexpectedEnd),
            ("2 +", UnexpectedEnd),
            ("(1 + 2", UnexpectedEnd),
            ("abc", UnexpectedCharacter('a')),
            ("12px", UnexpectedCharacter('p')),
            ("1 2", UnexpectedCharacter('2')),
            ("1 + ü", UnexpectedCharacter('ü')),
            ("3)", UnexpectedCharacter(')')),
            ("1.234,5", UnexpectedCharacter('1')),
            (".", UnexpectedCharacter('.')),
            ("5 / 0", DivisionByZero),
            ("5 / (2 - 2)", DivisionByZero),
            (huge.as_str(), TooLarge),
        ];
        for (text, expected) in cases {
            assert_eq!(evaluate(text), Err(expected), "{text}");
        }
    }

    #[test]
    fn deep_nesting_cannot_crash() {
        let nested = |depth| "(".repeat(depth) + "1" + &")".repeat(depth);
        assert_eq!(evaluate(&nested(MAX_DEPTH)), Ok(1.0));
        assert_eq!(evaluate(&nested(100_000)), Err(ExpressionError::TooDeep));
        assert_eq!(evaluate(&("-".repeat(100_000) + "1")), Ok(1.0));
    }
}
