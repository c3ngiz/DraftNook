//! The colors of program code. A small scanner finds the words that need one. It does not
//! understand the code, so it also works while someone is still writing it.

use std::ops::Range;

use draftnook_doc::{CodeLanguage, Color};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Token {
    Keyword,
    Text,
    Comment,
    Number,
}

impl Token {
    pub const ALL: [Self; 4] = [Self::Keyword, Self::Text, Self::Comment, Self::Number];

    pub fn color(self, is_dark: bool) -> Color {
        let (on_dark, on_light) = match self {
            Self::Keyword => (0xC4A7FF, 0x7A3EC8),
            Self::Text => (0xA5D88F, 0x2F7D32),
            Self::Comment => (0x918D86, 0x77736B),
            Self::Number => (0xF2B26B, 0xB0560B),
        };
        Color::hex(if is_dark { on_dark } else { on_light })
    }
}

/// How a language writes things.
struct Rules {
    line_comments: &'static [&'static str],
    block_comments: Option<(&'static str, &'static str)>,
    /// Start and end of texts. Those with `true` can have several lines. Longer ones first.
    quotes: &'static [(&'static str, bool)],
    /// With spaces between them.
    keywords: &'static str,
}

fn rules(language: CodeLanguage) -> Rules {
    match language {
        CodeLanguage::Plain => Rules {
            line_comments: &[],
            block_comments: None,
            quotes: &[],
            keywords: "",
        },
        CodeLanguage::Css => Rules {
            line_comments: &[],
            block_comments: Some(("/*", "*/")),
            quotes: &[("\"", false), ("'", false)],
            keywords: "@container @font-face @import @keyframes @layer @media @supports \
                !important auto calc inherit initial none unset var",
        },
        CodeLanguage::JavaScript => Rules {
            line_comments: &["//"],
            block_comments: Some(("/*", "*/")),
            quotes: &[("\"", false), ("'", false), ("`", true)],
            keywords: "as async await break case catch class const continue default delete do \
                else enum export extends false finally for from function if implements \
                import in instanceof interface let new null of private public readonly \
                return static super switch this throw true try type typeof undefined \
                var void while yield",
        },
        CodeLanguage::Json => Rules {
            line_comments: &[],
            block_comments: None,
            quotes: &[("\"", false)],
            keywords: "false null true",
        },
        CodeLanguage::Python => Rules {
            line_comments: &["#"],
            block_comments: None,
            quotes: &[("\"\"\"", true), ("'''", true), ("\"", false), ("'", false)],
            keywords: "False None True and as assert async await break class continue def del \
                elif else except finally for from global if import in is lambda match \
                nonlocal not or pass raise return self try while with yield",
        },
        CodeLanguage::Rust => Rules {
            line_comments: &["//"],
            block_comments: Some(("/*", "*/")),
            quotes: &[("\"", true)],
            keywords: "Self as async await break const continue crate dyn else enum extern \
                false fn for if impl in let loop match mod move mut pub ref return \
                self static struct super trait true type unsafe use where while",
        },
    }
}

/// The parts of the code that need a color, from the start to the end. Texts and comments
/// that are not finished reach to the end of the line or of the code.
pub(crate) fn tokens(language: CodeLanguage, code: &str) -> Vec<(Range<usize>, Token)> {
    let rules = rules(language);
    let mut found = vec![];
    let mut at = 0;
    while let Some(first) = code[at..].chars().next() {
        let rest = &code[at..];
        let line = rest.find('\n').unwrap_or(rest.len());
        let (length, token) = if starts_with_any(rest, rules.line_comments) {
            (line, Some(Token::Comment))
        } else if let Some((start, end)) = rules.block_comments
            && let Some(inside) = rest.strip_prefix(start)
        {
            let end = inside.find(end).map(|at| start.len() + at + end.len());
            (end.unwrap_or(rest.len()), Some(Token::Comment))
        } else if let Some((quote, has_lines)) = starting_quote(rest, rules.quotes) {
            let limit = if has_lines { rest.len() } else { line };
            (text_length(&rest[..limit], quote), Some(Token::Text))
        } else if language == CodeLanguage::Rust
            && first == '\''
            && let Some(length) = rust_character(rest)
        {
            (length, Some(Token::Text))
        } else if first.is_ascii_digit() {
            let is_part = |c: char| c.is_alphanumeric() || ['.', '_', '%'].contains(&c);
            // `0..10` has two numbers.
            let length = rest.find(|c| !is_part(c)).unwrap_or(rest.len());
            let length = rest[..length].find("..").unwrap_or(length);
            (length, Some(Token::Number))
        } else if is_word(first) || ['@', '!'].contains(&first) {
            // CSS writes names with hyphens.
            let is_part = |c: char| is_word(c) || (c == '-' && language == CodeLanguage::Css);
            let after = &rest[first.len_utf8()..];
            let end = after.find(|c| !is_part(c)).unwrap_or(after.len());
            let length = first.len_utf8() + end;
            let is_keyword = rules
                .keywords
                .split(' ')
                .any(|word| word == &rest[..length]);
            (length, is_keyword.then_some(Token::Keyword))
        } else {
            (first.len_utf8(), None)
        };
        found.extend(token.map(|token| (at..at + length, token)));
        at += length;
    }
    found
}

fn is_word(character: char) -> bool {
    character.is_alphanumeric() || character == '_'
}

fn starts_with_any(text: &str, starts: &[&str]) -> bool {
    starts.iter().any(|start| text.starts_with(start))
}

fn starting_quote(text: &str, quotes: &[(&'static str, bool)]) -> Option<(&'static str, bool)> {
    let mut quotes = quotes.iter();
    quotes.find(|(quote, _)| text.starts_with(quote)).copied()
}

/// How long the text with its quotes is. A backslash hides the character after it.
fn text_length(text: &str, quote: &str) -> usize {
    let mut is_hidden = false;
    for (index, character) in text.char_indices().skip(quote.chars().count()) {
        if is_hidden {
            is_hidden = false;
        } else if character == '\\' {
            is_hidden = true;
        } else if text[index..].starts_with(quote) {
            return index + quote.len();
        }
    }
    text.len()
}

/// In Rust, `'a'` is a character, and `'a` is a lifetime.
fn rust_character(text: &str) -> Option<usize> {
    let mut characters = text.char_indices().skip(1);
    let (_, first) = characters.next()?;
    if first == '\\' {
        characters.next();
        let line = text.find('\n').unwrap_or(text.len());
        return text[..line].get(3..)?.find('\'').map(|end| 3 + end + 1);
    }
    let (index, second) = characters.next()?;
    (second == '\'').then_some(index + 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Marks each token with the first letter of its kind.
    fn marked(language: CodeLanguage, code: &str) -> String {
        let mut marked = code.to_owned();
        for (range, token) in tokens(language, code).into_iter().rev() {
            let kind = &format!("{token:?}")[..1];
            marked.replace_range(range.clone(), &format!("{kind}<{}>", &code[range]));
        }
        marked
    }

    #[test]
    fn words_get_a_kind() {
        for (language, code, expected) in [
            (
                CodeLanguage::Rust,
                "let x = 0..10; // no \"text\"",
                "K<let> x = N<0>..N<10>; C<// no \"text\">",
            ),
            (
                CodeLanguage::Rust,
                "fn a<'a>(c: 'x', d: '\\'', letter: 1.5)",
                "K<fn> a<'a>(c: T<'x'>, d: T<'\\''>, letter: N<1.5>)",
            ),
            (
                CodeLanguage::JavaScript,
                "const a = `one\ntwo` /* three */ + 'it\\'s'",
                "K<const> a = T<`one\ntwo`> C</* three */> + T<'it\\'s'>",
            ),
            (
                CodeLanguage::Python,
                "def f(): # Größe\n  \"\"\"a \"b\" c\"\"\"",
                "K<def> f(): C<# Größe>\n  T<\"\"\"a \"b\" c\"\"\">",
            ),
            (
                CodeLanguage::Css,
                "@media { a-none: 10px !important }",
                "K<@media> { a-none: N<10px> K<!important> }",
            ),
            (CodeLanguage::Json, "{\"a\": null}", "{T<\"a\">: K<null>}"),
            (CodeLanguage::Plain, "let 1 // \"", "let N<1> // \""),
        ] {
            assert_eq!(marked(language, code), expected);
        }
    }

    #[test]
    fn unfinished_code_has_colors() {
        for (code, expected) in [
            ("a = \"open\nlet b", "a = T<\"open>\nK<let> b"),
            ("a = `open\nlet b", "a = T<`open\nlet b>"),
            ("1 /* open\nlet b", "N<1> C</* open\nlet b>"),
            ("\"ends with \\", "T<\"ends with \\>"),
            ("\"", "T<\">"),
            ("/*", "C</*>"),
        ] {
            assert_eq!(marked(CodeLanguage::JavaScript, code), expected);
        }
        for code in ["'", "'\\", "'\\'", "'ä", "'\\n"] {
            // Must not fail, no matter what the result is.
            tokens(CodeLanguage::Rust, code);
        }
    }
}
