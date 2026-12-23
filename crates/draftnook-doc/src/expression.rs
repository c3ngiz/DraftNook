//! Small formulas like `count + 1`. They set variables and decide conditions in a prototype.
//!
//! A text becomes a list of tokens, the tokens become a tree, and the tree becomes a value.
//! The language has no loops and no functions, so it always ends and reaches nothing outside.

use std::fmt;

use crate::{Color, Document, Modes, Variable, VariableId, VariableKind, VariableValue};

/// How many parts a formula can have. Each of them can lie in another one, and this leaves
/// enough room on the stack.
const MAX_PARTS: usize = 200;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExpressionError {
    /// The number of characters before the problem.
    pub at: usize,
    pub message: String,
}

impl fmt::Display for ExpressionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Character {}: {}", self.at + 1, self.message)
    }
}

impl std::error::Error for ExpressionError {}

fn error<T>(at: usize, message: impl Into<String>) -> Result<T, ExpressionError> {
    let message = message.into();
    Err(ExpressionError { at, message })
}

#[derive(Debug, Clone, PartialEq)]
enum Token {
    Value(VariableValue),
    /// Written as a word, or as `{any name}`.
    Name(String),
    Operator(Operator),
    Not,
    Open,
    Close,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Operator {
    Or,
    And,
    Equal,
    NotEqual,
    Less,
    LessOrEqual,
    Greater,
    GreaterOrEqual,
    Plus,
    Minus,
    Times,
    Divided,
}

/// The level of a comparison.
const COMPARISON: u8 = 3;

impl Operator {
    /// The higher one is calculated first.
    fn level(self) -> u8 {
        match self {
            Self::Or => 1,
            Self::And => 2,
            Self::Equal | Self::NotEqual => COMPARISON,
            Self::Less | Self::LessOrEqual | Self::Greater | Self::GreaterOrEqual => COMPARISON,
            Self::Plus | Self::Minus => 4,
            Self::Times | Self::Divided => 5,
        }
    }
}

/// A part of the text, with the number of characters before it.
type Placed = (Token, usize);

fn tokens(text: &str) -> Result<Vec<Placed>, ExpressionError> {
    let chars: Vec<char> = text.chars().collect();
    let mut found = vec![];
    let mut at = 0;
    while let Some(&first) = chars.get(at) {
        let rest = &chars[at + 1..];
        let while_true = |is_part: fn(char) -> bool| {
            let length = rest.iter().take_while(|next| is_part(**next)).count();
            chars[at..=at + length].iter().collect::<String>()
        };
        let until = |end: char| {
            let length = rest.iter().position(|next| *next == end)?;
            Some(rest[..length].iter().collect::<String>())
        };
        let pair = [Some(first), rest.first().copied()];
        let is_word = |next: char| next.is_alphanumeric() || next == '_';
        let (token, length) = match pair {
            [Some(' ' | '\t' | '\n'), _] => {
                at += 1;
                continue;
            }
            [Some('='), Some('=')] => (Token::Operator(Operator::Equal), 2),
            [Some('!'), Some('=')] => (Token::Operator(Operator::NotEqual), 2),
            [Some('<'), Some('=')] => (Token::Operator(Operator::LessOrEqual), 2),
            [Some('>'), Some('=')] => (Token::Operator(Operator::GreaterOrEqual), 2),
            [Some('='), _] => (Token::Operator(Operator::Equal), 1),
            [Some('<'), _] => (Token::Operator(Operator::Less), 1),
            [Some('>'), _] => (Token::Operator(Operator::Greater), 1),
            [Some('+'), _] => (Token::Operator(Operator::Plus), 1),
            [Some('-' | '−'), _] => (Token::Operator(Operator::Minus), 1),
            [Some('*' | '×'), _] => (Token::Operator(Operator::Times), 1),
            [Some('/'), _] => (Token::Operator(Operator::Divided), 1),
            [Some('('), _] => (Token::Open, 1),
            [Some(')'), _] => (Token::Close, 1),
            [Some(quote @ ('"' | '\'')), _] => match until(quote) {
                Some(text) => {
                    let length = text.chars().count() + 2;
                    (Token::Value(VariableValue::Text(text)), length)
                }
                None => return error(at, "This text has no end"),
            },
            [Some('{'), _] => match until('}') {
                Some(name) => {
                    let length = name.chars().count() + 2;
                    (Token::Name(name), length)
                }
                None => return error(at, "This name needs a } at its end"),
            },
            [Some('#'), _] => {
                let code = while_true(char::is_alphanumeric);
                let full = if code.len() == 7 {
                    code.clone() + "FF"
                } else {
                    code.clone()
                };
                match full.parse::<Color>() {
                    Ok(color) => {
                        let length = code.chars().count();
                        (Token::Value(VariableValue::Color(color)), length)
                    }
                    Err(_) => return error(at, "A color looks like #FF8800"),
                }
            }
            [Some('0'..='9' | '.'), _] => {
                let digits = while_true(|next| next.is_ascii_digit() || next == '.');
                match digits.parse() {
                    Ok(number) => (Token::Value(VariableValue::Number(number)), digits.len()),
                    Err(_) => return error(at, "This is not a number"),
                }
            }
            _ if first.is_alphabetic() || first == '_' => {
                let word = while_true(is_word);
                let length = word.chars().count();
                let token = match &word[..] {
                    "and" => Token::Operator(Operator::And),
                    "or" => Token::Operator(Operator::Or),
                    "not" => Token::Not,
                    "true" => Token::Value(VariableValue::Boolean(true)),
                    "false" => Token::Value(VariableValue::Boolean(false)),
                    _ => Token::Name(word),
                };
                (token, length)
            }
            _ => return error(at, format!("“{first}” has no meaning here")),
        };
        found.push((token, at));
        at += length;
    }
    Ok(found)
}

#[derive(Debug)]
enum Tree {
    Value(VariableValue),
    Name(String, usize),
    Minus(Box<Tree>, usize),
    Not(Box<Tree>, usize),
    Two(Operator, usize, Box<[Tree; 2]>),
}

struct Parser {
    /// Backwards, so that the next one can be taken off the end.
    tokens: Vec<Placed>,
    /// The number of characters in the text.
    end: usize,
    parts: usize,
}

impl Parser {
    fn count(&mut self, at: usize) -> Result<(), ExpressionError> {
        self.parts += 1;
        match self.parts > MAX_PARTS {
            true => error(at, "This formula is too long"),
            false => Ok(()),
        }
    }

    /// One side of an operator: everything that is calculated before operators below `level`.
    fn side(&mut self, level: u8) -> Result<Tree, ExpressionError> {
        let mut left = self.operand()?;
        while let Some(&(Token::Operator(operator), at)) = self.tokens.last()
            && operator.level() >= level
        {
            self.tokens.pop();
            self.count(at)?;
            // `1 - 2 - 3` starts at the left, so the same level is not a part of the right side.
            let right = self.side(operator.level() + 1)?;
            left = Tree::Two(operator, at, Box::new([left, right]));
        }
        Ok(left)
    }

    fn operand(&mut self) -> Result<Tree, ExpressionError> {
        let Some((token, at)) = self.tokens.pop() else {
            return error(self.end, "Something is missing here");
        };
        self.count(at)?;
        match token {
            Token::Value(value) => Ok(Tree::Value(value)),
            Token::Name(name) => Ok(Tree::Name(name, at)),
            Token::Operator(Operator::Minus) => Ok(Tree::Minus(self.operand()?.into(), at)),
            // `not a = b` means that they are different.
            Token::Not => Ok(Tree::Not(self.side(COMPARISON)?.into(), at)),
            Token::Open => {
                let inside = self.side(0)?;
                match self.tokens.pop() {
                    Some((Token::Close, _)) => Ok(inside),
                    _ => error(at, "This bracket is never closed"),
                }
            }
            Token::Operator(_) | Token::Close => error(at, "A value is missing before this"),
        }
    }
}

fn parse(text: &str) -> Result<Tree, ExpressionError> {
    let mut tokens = tokens(text)?;
    tokens.reverse();
    let mut parser = Parser {
        tokens,
        end: text.chars().count(),
        parts: 0,
    };
    let tree = parser.side(0)?;
    match parser.tokens.last() {
        Some((Token::Close, at)) => error(*at, "This bracket was never opened"),
        Some((_, at)) => error(*at, "An operator like + is missing before this"),
        None => Ok(tree),
    }
}

fn number(value: VariableValue, at: usize) -> Result<f64, ExpressionError> {
    match value {
        VariableValue::Number(number) => Ok(number),
        _ => error(at, "This needs numbers"),
    }
}

fn boolean(value: VariableValue, at: usize) -> Result<bool, ExpressionError> {
    match value {
        VariableValue::Boolean(boolean) => Ok(boolean),
        _ => error(at, "This needs true or false"),
    }
}

/// Like it is shown to somebody. `None` for an alias.
fn written(value: &VariableValue) -> Option<String> {
    Some(match value {
        VariableValue::Text(text) => text.clone(),
        // Hides that computers cannot store 0.1 exactly.
        VariableValue::Number(number) => ((number * 1e9).round() / 1e9).to_string(),
        VariableValue::Boolean(boolean) => boolean.to_string(),
        VariableValue::Color(color) => color.to_string(),
        VariableValue::Alias(_) => return None,
    })
}

type Lookup<'a> = &'a dyn Fn(&str) -> Option<VariableValue>;

impl Tree {
    fn value(self, variable: Lookup) -> Result<VariableValue, ExpressionError> {
        Ok(match self {
            Self::Value(value) => value,
            Self::Name(name, at) => match variable(&name) {
                Some(value) => value,
                None => {
                    return error(
                        at,
                        format!("There is no variable “{name}”. Names with a / look like {{a/b}}"),
                    );
                }
            },
            Self::Minus(tree, at) => VariableValue::Number(-number(tree.value(variable)?, at)?),
            Self::Not(tree, at) => VariableValue::Boolean(!boolean(tree.value(variable)?, at)?),
            Self::Two(operator, at, sides) => {
                let [left, right] = *sides;
                let (left, right) = (left.value(variable)?, right.value(variable)?);
                calculate(operator, at, left, right)?
            }
        })
    }
}

fn calculate(
    operator: Operator,
    at: usize,
    left: VariableValue,
    right: VariableValue,
) -> Result<VariableValue, ExpressionError> {
    let kinds = [left.kind(), right.kind()];
    let is_text = kinds.contains(&Some(VariableKind::Text));
    let numbers = |left, right| Ok([number(left, at)?, number(right, at)?]);
    let compared = |left, right, is_right: fn(&f64, &f64) -> bool| {
        let [left, right] = numbers(left, right)?;
        Ok(VariableValue::Boolean(is_right(&left, &right)))
    };
    let calculated = |left, right, result: fn(f64, f64) -> f64| {
        let [left, right] = numbers(left, right)?;
        Ok(VariableValue::Number(result(left, right)))
    };
    match operator {
        Operator::Or => Ok(VariableValue::Boolean(
            boolean(left, at)? | boolean(right, at)?,
        )),
        Operator::And => Ok(VariableValue::Boolean(
            boolean(left, at)? & boolean(right, at)?,
        )),
        Operator::Equal | Operator::NotEqual if kinds[0] != kinds[1] => {
            error(at, "These are different kinds of values")
        }
        Operator::Equal => Ok(VariableValue::Boolean(left == right)),
        Operator::NotEqual => Ok(VariableValue::Boolean(left != right)),
        Operator::Less => compared(left, right, f64::lt),
        Operator::LessOrEqual => compared(left, right, f64::le),
        Operator::Greater => compared(left, right, f64::gt),
        Operator::GreaterOrEqual => compared(left, right, f64::ge),
        Operator::Plus if is_text => {
            let joined = [left, right].iter().filter_map(written).collect();
            Ok(VariableValue::Text(joined))
        }
        Operator::Plus => calculated(left, right, |left, right| left + right),
        Operator::Minus => calculated(left, right, |left, right| left - right),
        Operator::Times => calculated(left, right, |left, right| left * right),
        Operator::Divided if right == VariableValue::Number(0.0) => {
            error(at, "Nothing can be divided by zero")
        }
        Operator::Divided => calculated(left, right, |left, right| left / right),
    }
}

/// How a stored formula names a variable, so that the variable can get another name.
fn stored_name(id: VariableId) -> String {
    format!("#{}", id.0)
}

impl Document {
    fn variables(&self) -> impl Iterator<Item = &Variable> {
        self.collections().iter().flat_map(|all| &all.variables)
    }

    /// shortcut: with the same name in two collections, the first one is meant. Add the name
    /// of the collection once that happens in a real design.
    fn named(&self, name: &str) -> Option<&Variable> {
        let mut all = self.variables();
        let found = all.find(|variable| variable.name == name);
        found.or_else(|| {
            let mut all = self.variables();
            all.find(|variable| stored_name(variable.id) == name)
        })
    }

    /// The result of a formula. `value` knows what a variable is worth at the moment.
    pub fn calculate(
        &self,
        formula: &str,
        value: impl Fn(VariableId) -> Option<VariableValue>,
    ) -> Result<VariableValue, ExpressionError> {
        let lookup = |name: &str| value(self.named(name)?.id);
        let result = parse(formula)?.value(&lookup)?;
        match result.is_valid() {
            true => Ok(result),
            false => error(0, "The result is too large"),
        }
    }

    /// What a formula sets a variable to, where these modes are chosen.
    pub fn new_value(
        &self,
        variable: VariableId,
        formula: &str,
        modes: &Modes,
    ) -> Result<VariableValue, ExpressionError> {
        let result = self.calculate(formula, |id| self.variable_value(id, modes).cloned())?;
        let kind = self.variable(variable).map(|variable| variable.kind);
        match kind {
            Some(kind) if result.kind() == Some(kind) => Ok(result),
            Some(VariableKind::Color) => error(0, "The result has to be a color"),
            Some(VariableKind::Number) => error(0, "The result has to be a number"),
            Some(VariableKind::Text) => error(0, "The result has to be a text"),
            Some(VariableKind::Boolean) => error(0, "The result has to be true or false"),
            None => error(0, "The variable is gone"),
        }
    }

    /// Whether a condition is fulfilled, where these modes are chosen.
    pub fn is_fulfilled(&self, condition: &str, modes: &Modes) -> Result<bool, ExpressionError> {
        let result = self.calculate(condition, |id| self.variable_value(id, modes).cloned())?;
        boolean(result, 0)
    }

    /// From what somebody typed to what is saved. Names that do not exist stay as they are.
    pub fn stored_formula(&self, typed: &str) -> String {
        replace_names(typed, |name| {
            let id = self.named(name)?.id;
            Some(format!("{{{}}}", stored_name(id)))
        })
    }

    /// From what is saved to what somebody can read and type.
    pub fn typed_formula(&self, stored: &str) -> String {
        replace_names(stored, |name| {
            let name = &self.named(name)?.name;
            let is_word =
                matches!(tokens(name).as_deref(), Ok([(Token::Name(word), _)]) if word == name);
            Some(if is_word {
                name.clone()
            } else {
                format!("{{{name}}}")
            })
        })
    }
}

/// Text that is no formula yet stays as it is.
pub(crate) fn replace_names(text: &str, mut new: impl FnMut(&str) -> Option<String>) -> String {
    let Ok(tokens) = tokens(text) else {
        return text.to_owned();
    };
    let chars: Vec<char> = text.chars().collect();
    let mut result = String::new();
    let mut done = 0;
    for (token, at) in tokens {
        let Token::Name(name) = token else {
            continue;
        };
        let brackets = if chars[at] == '{' { 2 } else { 0 };
        if let Some(new) = new(&name) {
            result.extend(&chars[done..at]);
            result.push_str(&new);
            done = at + name.chars().count() + brackets;
        }
    }
    result.extend(&chars[done..]);
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Collection, Mode, Op};
    use std::collections::BTreeMap;

    fn example() -> Document {
        let mut document = Document::new();
        document.add_page("Page 1");
        let mode = document.reserve_mode_id();
        let mut variable = |name: &str, value: VariableValue| Variable {
            id: document.reserve_variable_id(),
            name: name.to_owned(),
            kind: value.kind().unwrap(),
            values: BTreeMap::from([(mode, value)]),
        };
        let variables = vec![
            variable("count", VariableValue::Number(2.0)),
            variable("surface/card", VariableValue::Color(Color::hex(0xFF8800))),
            variable("name", VariableValue::Text("Robin".to_owned())),
            variable("is_on", VariableValue::Boolean(true)),
            variable("and", VariableValue::Number(7.0)),
        ];
        let collection = Collection {
            id: document.reserve_collection_id(),
            name: "All".to_owned(),
            modes: vec![Mode {
                id: mode,
                name: "Mode 1".to_owned(),
            }],
            variables,
        };
        document
            .apply(Op::SetCollections(vec![collection]))
            .unwrap();
        document
    }

    fn result(formula: &str) -> Result<VariableValue, ExpressionError> {
        let document = example();
        let modes = BTreeMap::new();
        document.calculate(formula, |id| document.variable_value(id, &modes).cloned())
    }

    #[test]
    fn numbers_follow_the_usual_order() {
        for (formula, expected) in [
            ("1 + 2 * 3", 7.0),
            ("(1 + 2) * 3", 9.0),
            ("10 - 3 - 2", 5.0),
            ("12 / 3 / 2", 2.0),
            ("-2 * -count", 4.0),
            ("count+1", 3.0),
            ("{and} − .5", 6.5),
        ] {
            assert_eq!(
                result(formula),
                Ok(VariableValue::Number(expected)),
                "{formula}"
            );
        }
    }

    #[test]
    fn conditions_are_true_or_false() {
        for (formula, expected) in [
            ("count >= 2 and count < 3", true),
            ("false or not false and true", true),
            ("true or true and false", true),
            ("not count = 2", false),
            ("not is_on or count != 2", false),
            ("name == \"Robin\"", true),
            ("{surface/card} = #FF8800", true),
        ] {
            assert_eq!(
                result(formula),
                Ok(VariableValue::Boolean(expected)),
                "{formula}"
            );
        }
    }

    #[test]
    fn a_text_can_contain_other_values() {
        let text = |text: &str| Ok(VariableValue::Text(text.to_owned()));
        assert_eq!(result("'Hi ' + name"), text("Hi Robin"));
        assert_eq!(result("0.1 + 0.2 + \" €\""), text("0.3 €"));
    }

    #[test]
    fn errors_say_where_they_are() {
        for (formula, at) in [
            ("", 0),
            ("1 +", 3),
            ("1 2", 2),
            ("* 2", 0),
            ("(1 + 2", 0),
            ("1 + 2)", 5),
            ("1 + \"a", 4),
            ("1 + {b", 4),
            ("1.2.3", 0),
            ("#12", 0),
            ("1 ? 2", 2),
            ("äö + missing", 0),
            ("count / 0", 6),
            ("1 + true", 2),
            ("1 = true", 2),
            ("not 1", 0),
            ("1 < 2 < 3", 6),
            ("is_on and 1", 6),
            ("999999999 * 999999999", 0),
        ] {
            assert_eq!(
                result(formula).map_err(|error| error.at),
                Err(at),
                "{formula}"
            );
        }
    }

    #[test]
    fn a_long_formula_does_not_crash() {
        for text in ["(", "-", "not ", "1+", "1*(", "not(-"] {
            let formula = format!("{}1", text.repeat(100_000));
            let message = result(&formula).unwrap_err().message;
            assert_eq!(message, "This formula is too long");
        }
    }

    #[test]
    fn a_formula_survives_another_name_of_its_variable() {
        let mut document = example();
        let typed = "count + 1 > {and} or name = 'count' or other";
        let stored = document.stored_formula(typed);
        assert!(!stored.contains("count +") && stored.contains("'count'"));
        assert_eq!(document.typed_formula(&stored), typed);
        assert_eq!(document.stored_formula(&stored), stored);

        let mut collections = document.collections().to_vec();
        collections[0].variables[0].name = "number of items".to_owned();
        document.apply(Op::SetCollections(collections)).unwrap();
        let formula = document.typed_formula(&stored);
        assert!(formula.starts_with("{number of items} + 1 >"));
        assert_eq!(document.stored_formula(&formula), stored);
    }
}
