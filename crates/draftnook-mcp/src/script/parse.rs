//! Splits a script into lines, words and texts. Nothing here knows what they mean.

/// Deeper designs are hard to read, and each level needs memory of the thread.
const MAX_DEPTH: usize = 32;
/// After all repeats. More would block the app for a noticeable time.
const MAX_LINES: usize = 5000;
const MAX_BYTES: usize = 10 * 1024 * 1024;

/// A line with those that are indented below it.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Line {
    /// Counted from 1, as agents and editors do.
    pub number: usize,
    pub text: String,
    pub inside: Vec<Line>,
}

impl Line {
    pub fn new(number: usize, text: String) -> Self {
        Self {
            number,
            text,
            inside: vec![],
        }
    }

    pub fn first_word(&self) -> &str {
        self.text.split(' ').next().unwrap_or_default()
    }

    /// Without the first word.
    pub fn rest(&self) -> &str {
        self.text[self.first_word().len()..].trim()
    }

    /// The number of the last line inside, or its own.
    pub fn end(&self) -> usize {
        self.inside.last().map_or(self.number, Line::end)
    }
}

/// What is wrong, and in which line. Whoever knows the line first adds it.
#[derive(Debug, PartialEq)]
pub(super) struct Fault {
    pub line: Option<usize>,
    pub text: String,
}

pub(super) type Read<T> = Result<T, Fault>;

impl From<String> for Fault {
    fn from(text: String) -> Self {
        Self { line: None, text }
    }
}

impl From<&str> for Fault {
    fn from(text: &str) -> Self {
        text.to_owned().into()
    }
}

impl Fault {
    pub fn at(mut self, line: &Line) -> Self {
        self.line.get_or_insert(line.number);
        self
    }
}

pub(super) fn parse(script: &str) -> Read<Vec<Line>> {
    let rows = script.lines().enumerate().map(|(index, line)| Row {
        number: index + 1,
        indent: line.len() - line.trim_start().len(),
        text: line.trim(),
    });
    let rows: Vec<_> = rows
        .filter(|row| !row.text.is_empty() && !row.text.starts_with("//"))
        .collect();
    let lines = siblings(&mut &rows[..], None, 0)?;
    let mut room = Room {
        lines: MAX_LINES,
        bytes: MAX_BYTES,
    };
    repeated(lines, &mut room)
}

struct Row<'a> {
    number: usize,
    indent: usize,
    text: &'a str,
}

/// Takes all rows that are further to the right than `around`.
fn siblings(rest: &mut &[Row], around: Option<usize>, depth: usize) -> Read<Vec<Line>> {
    let mut lines = vec![];
    while let Some((row, after)) = rest.split_first() {
        if around.is_some_and(|around| row.indent <= around) {
            break;
        }
        let mut line = Line::new(row.number, name_first(row.text));
        if depth >= MAX_DEPTH {
            let fault = Fault::from(format!("use at most {MAX_DEPTH} levels"));
            return Err(fault.at(&line));
        }
        *rest = after;
        line.inside = siblings(rest, Some(row.indent), depth + 1)?;
        lines.push(line);
    }
    Ok(lines)
}

/// `frame 0,0 : Card @card` means the same as `frame 0,0 @card : Card`. A text can really end
/// like this, so it stays as it is.
fn name_first(text: &str) -> String {
    const NAMED: [&str; 15] = [
        "frame",
        "group",
        "section",
        "rect",
        "ellipse",
        "line",
        "star",
        "polygon",
        "instance",
        "chart",
        "image",
        "file",
        "page",
        "dup",
        "textstyle",
    ];
    let word = text.split(' ').next().unwrap_or_default();
    if NAMED.contains(&word)
        && let (head, Some(_)) = cut(text)
        && let Some((rest, key)) = text.rsplit_once(' ')
        && is_key(key)
    {
        return format!("{head} {key}{}", &rest[head.len()..]);
    }
    text.to_owned()
}

/// `@card`, which stands for the ID of a new layer.
pub(super) fn is_key(word: &str) -> bool {
    let name = word.strip_prefix('@').unwrap_or_default();
    !name.is_empty() && name.chars().all(|c| c.is_alphanumeric() || c == '_')
}

/// What the repeats of a script may still add.
struct Room {
    lines: usize,
    bytes: usize,
}

impl Room {
    fn take(&mut self, line: &Line) -> Read<()> {
        let lines = self.lines.checked_sub(1);
        let bytes = self.bytes.checked_sub(line.text.len());
        let (Some(lines), Some(bytes)) = (lines, bytes) else {
            let text = format!("the script has more than {MAX_LINES} lines or 10 MB; send parts");
            return Err(Fault::from(text).at(line));
        };
        (self.lines, self.bytes) = (lines, bytes);
        Ok(())
    }
}

/// Replaces each `* a|b` by the block above it, with `a` instead of `$1` and `b` instead of `$2`.
fn repeated(lines: Vec<Line>, room: &mut Room) -> Read<Vec<Line>> {
    let is_row = |line: &Line| line.text.starts_with("* ");
    let mut all: Vec<Line> = vec![];
    let mut block: Option<Line> = None;
    let mut lines = lines.into_iter().peekable();
    while let Some(line) = lines.next() {
        if is_row(&line) {
            let Some(block) = &block else {
                return Err(Fault::from("\"*\" needs a block with $1 right above it").at(&line));
            };
            if let Some(inside) = line.inside.first() {
                let text = "a line with \"*\" only has values; put layers into the block above";
                return Err(Fault::from(text).at(inside));
            }
            let values: Vec<_> = line.text[2..].split('|').map(str::trim).collect();
            all.push(filled(block, &values, line.number, room)?);
            continue;
        }
        block = None;
        if lines.peek().is_some_and(is_row) {
            block = Some(line);
        } else {
            room.take(&line)?;
            all.push(line);
        }
    }
    for line in &mut all {
        line.inside = repeated(std::mem::take(&mut line.inside), room)?;
    }
    Ok(all)
}

fn filled(block: &Line, values: &[&str], number: usize, room: &mut Room) -> Read<Line> {
    let mut parts = block.text.split('$');
    let mut text = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        match part.chars().next().and_then(|digit| digit.to_digit(10)) {
            Some(digit @ 1..) => {
                // Without a value, it is empty. So one block can serve slightly different rows.
                text += values.get(digit as usize - 1).copied().unwrap_or_default();
                text += &part[1..];
            }
            _ => {
                text.push('$');
                text += part;
            }
        }
    }
    let mut line = Line::new(number, text);
    room.take(&line)?;
    for inside in &block.inside {
        line.inside.push(filled(inside, values, number, room)?);
    }
    Ok(line)
}

/// Follows quotes and brackets from left to right.
#[derive(Default)]
struct Reader {
    quote: Option<char>,
    brackets: usize,
    before: Option<char>,
}

impl Reader {
    /// Whether this character is outside of quotes.
    fn is_plain(&mut self, c: char) -> bool {
        let before = self.before.replace(c);
        if let Some(quote) = self.quote {
            if c == quote && before != Some('\\') {
                self.quote = None;
            }
            return false;
        }
        // A quote only starts where a value starts. So `Don't` is a word.
        if matches!(c, '"' | '\'') && before.is_none_or(|before| " =$,(:|".contains(before)) {
            self.quote = Some(c);
            return false;
        }
        match c {
            '(' => self.brackets += 1,
            ')' => self.brackets = self.brackets.saturating_sub(1),
            _ => {}
        }
        true
    }
}

/// Splits at a character that is outside of quotes and brackets.
pub(super) fn split(text: &str, at: char) -> Vec<&str> {
    let mut reader = Reader::default();
    let mut parts = vec![];
    let mut start = 0;
    for (index, c) in text.char_indices() {
        if reader.is_plain(c) && reader.brackets == 0 && c == at {
            parts.push(&text[start..index]);
            start = index + c.len_utf8();
        }
    }
    parts.push(&text[start..]);
    parts
}

pub(super) fn words(text: &str) -> Read<Vec<String>> {
    let mut reader = Reader::default();
    text.chars().for_each(|c| _ = reader.is_plain(c));
    if reader.quote.is_some() {
        return Err("a quote is not closed".into());
    }
    let words = split(text, ' ').into_iter();
    let words = words.filter(|word| !word.is_empty());
    Ok(words.map(str::to_owned).collect())
}

/// Splits `head : text`, if there is a text. It can contain anything, also ` : `, and `\n` is a
/// line break.
pub(super) fn cut(line: &str) -> (&str, Option<String>) {
    let mut reader = Reader::default();
    for (index, c) in line.char_indices() {
        let follows_space = reader.before.is_none_or(|before| before == ' ');
        let is_plain = reader.is_plain(c);
        let after = &line[index + c.len_utf8()..];
        if c == ':' && is_plain && follows_space && (after.is_empty() || after.starts_with(' ')) {
            let text = after.strip_prefix(' ').unwrap_or(after);
            return (line[..index].trim_end(), Some(unescaped(text)));
        }
    }
    (line, None)
}

/// `\n` is a line break, and `\\n` are these two characters.
pub(super) fn unescaped(text: &str) -> String {
    let parts = text.split("\\\\n").map(|part| part.replace("\\n", "\n"));
    parts.collect::<Vec<_>>().join("\\n")
}

/// The way back, so that every text and name stays on one line.
pub(super) fn escaped(text: &str) -> String {
    let text = text.replace("\\n", "\\\\n").replace("\r\n", "\\n");
    text.replace(['\n', '\r', '\u{2028}', '\u{2029}'], "\\n")
}

fn inside_quotes(word: &str) -> Option<&str> {
    let inside = |quote| word.strip_prefix(quote)?.strip_suffix(quote);
    inside('"').or_else(|| inside('\''))
}

pub(super) fn has_quotes(word: &str) -> bool {
    inside_quotes(word).is_some()
}

/// The content of a word that can have quotes.
pub(super) fn plain(word: &str) -> String {
    match inside_quotes(word) {
        Some(inside) => inside.replace("\\\"", "\""),
        None => word.to_owned(),
    }
}

/// Adds quotes where `words` would split something, or somebody could read it differently.
pub(super) fn quoted(text: &str) -> String {
    let is_special = |c: char| c.is_whitespace() || "|:,;=()\"'@#$%\\".contains(c);
    match !text.is_empty() && !text.contains(is_special) {
        true => text.to_owned(),
        false => format!("\"{}\"", escaped(text).replace('"', "\\\"")),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn texts(lines: &[Line]) -> Vec<String> {
        let mut all = vec![];
        for line in lines {
            all.push(format!("{} {}", line.number, line.text));
            all.extend(texts(&line.inside).iter().map(|text| format!(" {text}")));
        }
        all
    }

    #[test]
    fn blocks_are_repeated_with_their_values() {
        let script = "frame : A\n\n // no line\n  frame $1,0 : $2\n   text $3 : $2 $0 $\n  \
                      * 10|Bob's|.b\n  * 20|Zug\n rect : last";
        let expected = [
            "1 frame : A",
            " 6 frame 10,0 : Bob's",
            "  6 text .b : Bob's $0 $",
            " 7 frame 20,0 : Zug",
            "  7 text  : Zug $0 $",
            " 8 rect : last",
        ];
        assert_eq!(texts(&parse(script).unwrap()), expected);
        assert_eq!(parse("* a").unwrap_err().line, Some(1));
        let inside = parse("rect $1\n* a\n text : b");
        assert_eq!(inside.unwrap_err().line, Some(3));
    }

    #[test]
    fn a_small_script_cannot_become_a_huge_one() {
        let rows = |indent: &str| format!("{indent}* x\n").repeat(200);
        let blocks = "frame\n frame\n  frame\n".to_owned();
        let script = blocks + &rows("  ") + &rows(" ") + &rows("");
        assert!(parse(&script).is_err());
        let deep: String = (0..200).map(|n| " ".repeat(n) + "frame\n").collect();
        assert!(parse(&deep).unwrap_err().text.contains("levels"));
    }

    #[test]
    fn words_keep_quotes_and_brackets_together() {
        let line = "text 1,2 name=\"a : b\" linear(90, #FFF) Don't : It's : \"5\" \\n \\\\n";
        let (head, text) = cut(line);
        let expected = ["text", "1,2", "name=\"a : b\"", "linear(90, #FFF)", "Don't"];
        assert_eq!(words(head).unwrap(), expected);
        assert_eq!(text.unwrap(), "It's : \"5\" \n \\n");
        assert_eq!(cut("text :"), ("text", Some(String::new())));
        assert_eq!(cut(": a : b"), ("", Some("a : b".to_owned())));
        let link = "on 1 open_link https://a.b";
        assert_eq!(cut(link), (link, None));
        assert!(words("name=\"a").is_err());
        assert_eq!(split("a,\"b,c\",(d,e)", ','), ["a", "\"b,c\"", "(d,e)"]);
    }

    #[test]
    fn names_go_before_the_text() {
        let first = name_first("frame 0,0 : Card \\n b @card");
        assert_eq!(first, "frame 0,0 @card : Card \\n b");
        assert_eq!(name_first("page : Late @late"), "page @late : Late");
        assert_eq!(name_first("text 0,0 : mail @bob"), "text 0,0 : mail @bob");
    }

    #[test]
    fn what_is_written_is_read_again() {
        for text in [
            "a b",
            "",
            "it's",
            "say \"it's\"",
            "a\nb",
            "a\\nb",
            "x=1",
            "ü|é",
        ] {
            let word = format!("k={}", quoted(text));
            assert_eq!(words(&word).unwrap(), [word.as_str()]);
            assert_eq!(unescaped(&plain(&word[2..])), text);
        }
        assert_eq!(unescaped(&escaped("a\nb\\nc")), "a\nb\\nc");
    }
}
