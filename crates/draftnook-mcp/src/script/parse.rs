//! Splits a script into lines, words and texts. Nothing here knows what they mean.

/// Deeper designs are hard to read, and each level needs memory of the thread.
const MAX_DEPTH: usize = 32;
/// After all repeats. More would block the app for a noticeable time.
const MAX_LINES: usize = 5000;
const MAX_BYTES: usize = 10 * 1024 * 1024;

/// A line with those inside of it: between `{` and `}`, or indented below it.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Line {
    /// Counted from 1, as agents and editors do.
    pub number: usize,
    /// The line with the values, if this one comes from a repeated block.
    pub row: Option<usize>,
    /// The place in the script after all repeats. No other line has the same.
    pub order: usize,
    pub text: String,
    pub has_braces: bool,
    pub inside: Vec<Line>,
    /// Why this line cannot work. The others can.
    pub fault: Option<String>,
}

impl Line {
    pub fn new(number: usize, text: String) -> Self {
        Self {
            number,
            row: None,
            order: 0,
            text,
            has_braces: false,
            inside: vec![],
            fault: None,
        }
    }

    /// Only this line is wrong, and nothing in it counts.
    fn broken(mut self, fault: String) -> Self {
        self.inside.clear();
        self.fault = Some(fault);
        self
    }

    /// The first line in this one that cannot work.
    pub fn first_fault(&self) -> Option<Fault> {
        let own = self.fault.clone().map(|text| Fault::from(text).at(self));
        own.or_else(|| self.inside.iter().find_map(Self::first_fault))
    }

    pub fn first_word(&self) -> &str {
        self.text.split(' ').next().unwrap_or_default()
    }

    /// Without the first word.
    pub fn rest(&self) -> &str {
        self.text[self.first_word().len()..].trim()
    }

    pub fn place(&self) -> Place {
        Place {
            number: self.number,
            row: self.row,
            order: self.order,
        }
    }

    /// The same line without its children.
    pub fn alone(&self, text: String) -> Self {
        Self {
            text,
            inside: vec![],
            ..self.clone()
        }
    }

    /// Without the line that has this place, and without everything in that one.
    pub fn without(&self, order: usize) -> Self {
        let inside = self.inside.iter().filter(|line| line.order != order);
        Self {
            inside: inside.map(|line| line.without(order)).collect(),
            ..self.alone(self.text.clone())
        }
    }

    /// Without everything that comes after this place.
    pub fn until(&self, order: usize) -> Self {
        let inside = self.inside.iter().filter(|line| line.order <= order);
        Self {
            inside: inside.map(|line| line.until(order)).collect(),
            ..self.alone(self.text.clone())
        }
    }

    pub fn find(&self, order: usize) -> Option<&Self> {
        if self.order == order {
            return Some(self);
        }
        self.inside.iter().find_map(|line| line.find(order))
    }

    /// The line around the one with this place.
    pub fn around(&self, order: usize) -> Option<&Self> {
        if self.inside.iter().any(|line| line.order == order) {
            return Some(self);
        }
        self.inside.iter().find_map(|line| line.around(order))
    }

    /// The places of all lines in this one, from top to bottom.
    pub fn orders(&self) -> Vec<usize> {
        let inside = self.inside.iter().flat_map(Self::orders);
        [self.order].into_iter().chain(inside).collect()
    }
}

/// What is wrong, and in which line. Whoever knows the line first adds it.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Fault {
    pub line: Option<Place>,
    pub text: String,
}

/// Which line is meant. See the fields of `Line`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Place {
    pub number: usize,
    pub row: Option<usize>,
    pub order: usize,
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
        self.line.get_or_insert(line.place());
        self
    }
}

/// The lines of a script.
#[derive(Debug, Default)]
pub(super) struct Parsed {
    pub lines: Vec<Line>,
    /// What was not clear, and how it was read.
    pub notes: Vec<String>,
}

pub(super) fn parse(script: &str) -> Read<Parsed> {
    let mut rows = Rows::read(script);
    let mut lines = vec![];
    while rows.at < rows.all.len() {
        lines.extend(rows.siblings(None, 0)?);
        // Only a `}` that closes nothing can stop this.
        if let Some(row) = rows.all.get(rows.at) {
            let note = format!("line {}: this }} closes nothing, ignored", row.number);
            rows.notes.push(note);
            rows.close();
        }
    }
    let mut room = Room {
        lines: MAX_LINES,
        bytes: MAX_BYTES,
    };
    let mut lines = listed(repeated(lines, None, &mut room)?, &mut room)?;
    let mut order = 0;
    lines.iter_mut().for_each(|line| number(line, &mut order));
    Ok(Parsed {
        lines,
        notes: rows.notes,
    })
}

fn number(line: &mut Line, next: &mut usize) {
    line.order = *next;
    *next += 1;
    line.inside.iter_mut().for_each(|line| number(line, next));
}

struct Row<'a> {
    number: usize,
    indent: usize,
    text: &'a str,
    /// How many `}` come before the text.
    closes: usize,
    has_braces: bool,
}

struct Rows<'a> {
    all: Vec<Row<'a>>,
    at: usize,
    notes: Vec<String>,
}

impl<'a> Rows<'a> {
    fn read(script: &'a str) -> Self {
        let mut all: Vec<Row> = vec![];
        for (index, line) in script.lines().enumerate() {
            let mut text = line.trim();
            if text.is_empty() || text.starts_with("//") {
                continue;
            }
            let mut closes = 0;
            while let Some(after) = text.strip_prefix('}') {
                closes += 1;
                text = after.trim_start();
            }
            let before = text.strip_suffix('{');
            let before = before.filter(|before| before.is_empty() || before.ends_with(' '));
            if let (Some(""), 0, Some(last)) = (before, closes, all.last_mut()) {
                last.has_braces = true;
                continue;
            }
            all.push(Row {
                number: index + 1,
                indent: line.len() - line.trim_start().len(),
                text: before.unwrap_or(text).trim_end(),
                closes,
                has_braces: before.is_some(),
            });
        }
        Self {
            all,
            at: 0,
            notes: vec![],
        }
    }

    /// Takes one `}`.
    fn close(&mut self) {
        if let Some(row) = self.all.get_mut(self.at) {
            row.closes -= 1;
            self.at += usize::from(row.closes == 0 && row.text.is_empty());
        }
    }

    /// Takes all rows until the next `}`, or those that are further to the right than `around`.
    fn siblings(&mut self, around: Option<usize>, depth: usize) -> Read<Vec<Line>> {
        let mut lines = vec![];
        while let Some(row) = self.all.get(self.at) {
            if row.closes > 0 || around.is_some_and(|around| row.indent <= around) {
                break;
            }
            let (indent, has_braces) = (row.indent, row.has_braces);
            let mut line = Line::new(row.number, name_first(row.text, has_braces));
            line.has_braces = has_braces;
            if depth >= MAX_DEPTH {
                let fault = Fault::from(format!("use at most {MAX_DEPTH} levels"));
                return Err(fault.at(&line));
            }
            self.at += 1;
            line.inside = self.siblings((!has_braces).then_some(indent), depth + 1)?;
            if has_braces {
                if self.at == self.all.len() {
                    let number = line.number;
                    let note = format!("line {number}: no }} for this {{, so all below is in it");
                    self.notes.insert(0, note);
                }
                self.close();
            }
            lines.push(line);
        }
        Ok(lines)
    }
}

/// `frame 0,0 : Card @card` means the same as `frame 0,0 @card : Card`. A text can really end
/// like this, so it stays as it is.
fn name_first(text: &str, has_braces: bool) -> String {
    const NAMED: [&str; 16] = [
        "frame",
        "group",
        "section",
        "rect",
        "ellipse",
        "circle",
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
    // `16,56,328,80 chart line` has the kind behind the place.
    if let Some((place, rest)) = text.split_once(' ')
        && place.starts_with(|c: char| c.is_ascii_digit())
        && place.contains(',')
        && let (word @ ("chart" | "svg" | "image"), rest) =
            rest.split_once(' ').unwrap_or((rest, ""))
    {
        return format!("{word} {place} {rest}").trim_end().to_owned();
    }
    let word = text.split(' ').next().unwrap_or_default();
    if (has_braces || NAMED.contains(&word))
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

    fn take_all(&mut self, line: &Line) -> Read<()> {
        self.take(line)?;
        line.inside.iter().try_for_each(|line| self.take_all(line))
    }
}

/// Whether the line has the values for the block above it.
fn is_row(line: &Line) -> bool {
    line.text == "*" || line.text.starts_with("* ")
}

/// Replaces each `* a|b` by the block above it, with `a` instead of `$1` and `b` instead of `$2`.
/// `around` is the line that contains these.
fn repeated(lines: Vec<Line>, around: Option<&str>, room: &mut Room) -> Read<Vec<Line>> {
    let mut all: Vec<Line> = vec![];
    let mut block: Vec<Line> = vec![];
    let mut count = 0;
    // The lines after these can still belong to the next block.
    let mut done = 0;
    let mut lines = lines.into_iter().peekable();
    while let Some(line) = lines.next() {
        if is_row(&line) {
            if block.is_empty() {
                all.push(line.broken("\"*\" needs a block with $1 right above it".into()));
                continue;
            }
            if !line.inside.is_empty() {
                let text = "a line with \"*\" only has values; put layers into the block above";
                all.push(line.broken(text.into()));
                continue;
            }
            let values = split_values(line.text[1..].trim());
            if around.is_some_and(|around| (1..=values.len()).any(|n| has_value(around, n))) {
                let text = "the \"*\" lines belong below the whole block, not into it";
                return Err(Fault::from(text).at(&line));
            }
            let is_used = |n: &usize| block.iter().any(|line| uses(line, *n));
            let used = (1..=9).rev().find(is_used).unwrap_or(0);
            if values.len() > used && values != [""] {
                let given = values.len();
                let text = format!(
                    "{given} values, but the block uses {used}; write \\| for a | in a text"
                );
                all.push(line.broken(text));
                continue;
            }
            let values = Values {
                all: &values,
                index: count,
                row: line.number,
            };
            for line in &block {
                all.push(values.fill(line, room)?);
            }
            (count, done) = (count + 1, all.len());
            continue;
        }
        (block, count) = (vec![], 0);
        if let Some(row) = lines.peek().filter(|line| is_row(line)) {
            let given = split_values(&row.text[1..]).len();
            let above = all[done..].iter().rev();
            let above = above.take_while(|line| is_open(line, given)).count();
            block = all.split_off(all.len() - above);
            block.push(line);
        } else {
            room.take(&line)?;
            all.push(line);
        }
    }
    for line in &mut all {
        let inside = std::mem::take(&mut line.inside);
        line.inside = repeated(inside, Some(&line.text), room)?;
    }
    Ok(all)
}

/// At each `|` that has no `\` before it.
fn split_values(text: &str) -> Vec<String> {
    let text = text.replace("\\|", "\0");
    let values = text.split('|').map(str::trim);
    values.map(|value| value.replace('\0', "|")).collect()
}

/// Whether the text has `$1`, for example. `$1.50` and `$10` are prices.
fn has_value(text: &str, n: usize) -> bool {
    let name = format!("${n}");
    text.match_indices(&name).any(|(at, _)| {
        let mut after = text[at + name.len()..].chars();
        match after.next() {
            Some('.') => !after.next().is_some_and(|c| c.is_ascii_digit()),
            Some(c) => !c.is_ascii_digit(),
            None => true,
        }
    })
}

/// Whether the block needs this value. A block in it that has rows of its own only needs what
/// these rows need.
fn uses(block: &Line, n: usize) -> bool {
    let name = format!("${n}");
    let mut inside = block.inside.iter().enumerate();
    block.text.contains(&name)
        || inside.any(|(index, line)| !is_block(&block.inside, index) && uses(line, n))
}

/// Whether the line makes no sense without a row that has so many values. Then it belongs to
/// the block, even if that ends further below.
fn is_open(line: &Line, given: usize) -> bool {
    let has_steps = || {
        let is_single = steps(&line.text) == 1 && values_in(cut(&line.text).0) == 1;
        is_single && stepped(&line.text, 0) != stepped(&line.text, 1)
    };
    let needs = |line: &Line| (1..=given).any(|n| has_value(&line.text, n));
    line.fault.is_none() && (needs(line) || line.inside.iter().any(needs) || has_steps())
}

/// Whether the line at this place is repeated by those below it.
fn is_block(lines: &[Line], index: usize) -> bool {
    !is_row(&lines[index]) && lines.get(index + 1).is_some_and(is_row)
}

struct Values<'a> {
    all: &'a [String],
    /// Counted from 0, for steps.
    index: usize,
    row: usize,
}

impl Values<'_> {
    fn fill(&self, block: &Line, room: &mut Room) -> Read<Line> {
        let mut parts = block.text.split('$');
        let mut text = parts.next().unwrap_or_default().to_owned();
        for part in parts {
            match part.chars().next().and_then(|digit| digit.to_digit(10)) {
                Some(digit @ 1..) => {
                    // Without a value, it is empty. So one block can serve slightly different
                    // rows.
                    let value = self.all.get(digit as usize - 1);
                    text += value.map_or("", String::as_str);
                    text += &part[1..];
                }
                _ => {
                    text.push('$');
                    text += part;
                }
            }
        }
        let mut line = block.alone(stepped(&text, self.index));
        line.row = Some(self.row);
        room.take(&line)?;
        for (index, inside) in block.inside.iter().enumerate() {
            line.inside.push(match is_block(&block.inside, index) {
                // Its own rows give it values.
                true => {
                    room.take_all(inside)?;
                    inside.clone()
                }
                false => self.fill(inside, room)?,
            });
        }
        Ok(line)
    }
}

/// `150+24` is 150, then 174, 198 and so on. Only before the text, and only among numbers.
fn stepped(line: &str, index: usize) -> String {
    let (head, _) = cut(line);
    if !head.contains('+') {
        return line.to_owned();
    }
    let step = |number: &str| {
        let (start, step) = number.split_once('+')?;
        let step = step.strip_suffix('n').unwrap_or(step);
        let [start, step] = [start, step].map(|part| part.parse::<f64>().ok());
        let value = start? + step? * index as f64;
        Some(((value * 1000.0).round() / 1000.0).to_string())
    };
    let words = split(head, ' ').into_iter().map(|word| {
        let (name, numbers) = match word.rsplit_once('=') {
            Some((name, _)) if has_quotes(word) || name.contains('"') => return word.to_owned(),
            Some((name, numbers)) => (format!("{name}="), numbers),
            None => (String::new(), word),
        };
        let is_number = |c: char| c.is_ascii_digit() || "+-.,|n".contains(c);
        if !numbers.contains('+') || !numbers.chars().all(is_number) {
            return word.to_owned();
        }
        let numbers = numbers.split(',');
        let numbers = numbers.map(|part| step(part).unwrap_or_else(|| part.to_owned()));
        name + &numbers.collect::<Vec<_>>().join(",")
    });
    words.collect::<Vec<_>>().join(" ") + &line[head.len()..]
}

/// `16|80,20 : A|B` stands for one line with `16,20 : A` and one with `80,20 : B`. Lines inside
/// can have as many values.
fn listed(lines: Vec<Line>, room: &mut Room) -> Read<Vec<Line>> {
    /// Here, `|` has another meaning.
    const OWN: [&str; 9] = [
        "vars", "svg", "replace", "find", "css", "tree", "check", "shot", "image",
    ];
    let mut all = vec![];
    for mut line in lines {
        if line.fault.is_some() {
            all.push(line);
            continue;
        }
        let is_own = OWN.contains(&line.first_word());
        if !is_own {
            line.text = whole_values(&line.text);
        }
        let count = match is_own {
            true => 1,
            false => values_in(cut(&line.text).0).max(steps(&line.text)),
        };
        if count > 1 {
            let ones = (0..count).map(|index| pick(&line, index, count));
            match ones.collect::<Read<Vec<_>>>() {
                Ok(ones) => {
                    ones.iter().try_for_each(|one| room.take_all(one))?;
                    all.extend(ones);
                }
                // It can be in a line inside, but all of them belong together.
                Err(fault) => all.push(line.broken(fault.text)),
            }
            continue;
        }
        if !is_own {
            line.inside = listed(line.inside, room)?;
        }
        all.push(line);
    }
    Ok(all)
}

/// `Value=10 %|4` without quotes. The names of the own properties are small, so a large letter
/// can only be a property of a component, and what follows belongs to its value.
fn whole_values(text: &str) -> String {
    let (head, _) = cut(text);
    let mut all: Vec<String> = vec![];
    for word in split(head, ' ') {
        let is_value = !word.is_empty()
            && !word.contains('=')
            && !word.starts_with(['@', '#', '$', '.', '"', '\''])
            && !word.contains(',');
        let open = all
            .last_mut()
            .filter(|last| is_value && last.starts_with(char::is_uppercase) && last.contains('='));
        match open {
            Some(last) => *last += &format!("\0{word}"),
            None => all.push(word.to_owned()),
        }
    }
    if !all.iter().any(|word| word.contains('\0')) {
        return text.to_owned();
    }
    let all = all.into_iter().map(|word| {
        let Some((name, value)) = word.split_once('=').filter(|_| word.contains('\0')) else {
            return word;
        };
        let values = value
            .split('|')
            .map(|value| quoted(&value.replace('\0', " ")));
        format!("{name}={}", values.collect::<Vec<_>>().join("|"))
    });
    all.collect::<Vec<_>>().join(" ") + &text[head.len()..]
}

/// `142,524|260,524` are two places, and not three values with a list in the middle.
fn places(part: &str) -> Option<Vec<&str>> {
    let places = split(part, '|');
    let sides = places.first().map_or(0, |place| split(place, ',').len());
    let is_same = |place: &&str| {
        let numbers = split(place, ',');
        numbers.len() == sides && numbers.iter().all(|side| side.parse::<f64>().is_ok())
    };
    (places.len() > 1 && sides > 1 && places.iter().all(is_same)).then_some(places)
}

/// `16,8+20 : A|B` has a text for each step.
fn steps(line: &str) -> usize {
    let (head, _) = cut(line);
    match stepped(head, 1) == stepped(head, 0) {
        true => 1,
        false => split_values(&line[head.len()..]).len(),
    }
}

/// How many values the longest list in these words has.
fn values_in(head: &str) -> usize {
    let words = split(head, ' ').into_iter();
    let parts = words.flat_map(|word| split(word, '='));
    let pieces = parts.flat_map(|part| match places(part) {
        Some(_) => vec![part],
        None => split(part, ','),
    });
    pieces
        .map(|piece| split(piece, '|').len())
        .max()
        .unwrap_or(1)
}

/// The line with the value at `index` of each list.
fn pick(line: &Line, index: usize, count: usize) -> Read<Line> {
    let wrong = |found: usize, text: &str| {
        let text = text.chars().take(40).collect::<String>();
        let text = format!("{text}: {found} values instead of {count}; write \\| for a |");
        Fault::from(text).at(line)
    };
    let (head, _) = cut(&line.text);
    let mut words = vec![];
    for word in split(head, ' ') {
        let mut parts = vec![];
        for part in split(word, '=') {
            if let Some(places) = places(part) {
                match places.get(index).filter(|_| places.len() == count) {
                    Some(place) => parts.push((*place).to_owned()),
                    None => return Err(wrong(places.len(), word)),
                }
                continue;
            }
            let mut pieces = vec![];
            for piece in split(part, ',') {
                let values = split(piece, '|');
                pieces.push(match values.len() {
                    1 => piece,
                    found if found == count => values[index],
                    found => return Err(wrong(found, word)),
                });
            }
            parts.push(pieces.join(","));
        }
        // An empty value leaves the property out.
        if parts.last().is_some_and(|last| !last.is_empty()) {
            words.push(parts.join("="));
        }
    }
    let mut text = line.text[head.len()..].to_owned();
    if text.contains('|') {
        let start = text.find(':').map_or(0, |at| at + 1);
        let values = split_values(&text[start..]);
        text = match values.len() {
            1 => format!(" : {}", values[0]),
            found if found == count => format!(" : {}", values[index]),
            found => return Err(wrong(found, text[start..].trim())),
        };
    }
    let mut one = line.alone(stepped(&(words.join(" ") + &text), index));
    for inside in &line.inside {
        one.inside.push(pick(inside, index, count)?);
    }
    Ok(one)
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
        if matches!(c, '"' | '\'') && before.is_none_or(|before| " =$,(:|./".contains(before)) {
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

    fn read(script: &str) -> Vec<String> {
        texts(&parse(script).unwrap().lines)
    }

    /// The line and the text of a mistake.
    fn wrong(script: &str) -> (usize, String) {
        let fault = match parse(script) {
            Ok(parsed) => parsed.lines.iter().find_map(Line::first_fault).unwrap(),
            Err(fault) => fault,
        };
        let place = fault.line.unwrap();
        (place.row.unwrap_or(place.number), fault.text)
    }

    /// Without this, a `$1` above the last line of a block would become a visible text.
    #[test]
    fn open_lines_above_belong_to_the_block() {
        let script = "frame : A\n 0,0 : Title $5\n 16,14+48 : $1\n 90,14+48 : $2\n * Mon|21\n \
                      * Tue|19\n 0,300 rect\n 0,9 : $1\n * a";
        let expected = [
            "1 frame : A",
            " 2 0,0 : Title $5",
            " 3 16,14 : Mon",
            " 4 90,14 : 21",
            " 3 16,62 : Tue",
            " 4 90,62 : 19",
            " 7 0,300 rect",
            " 8 0,9 : a",
        ];
        assert_eq!(read(script), expected);
        // These have their own values.
        let script = "0,0+9 : A|B\n5,0 : $1\n* c";
        assert_eq!(read(script), ["1 0,0 : A", "1 0,9 : B", "2 5,0 : c"]);
    }

    #[test]
    fn blocks_are_repeated_with_their_values() {
        let script = "frame : A\n\n // no line\n  frame $1,0 : $2\n   text $3 : $2 $0 $\n  \
                      * 10|Bob's|.b\n  * 20|Zug\n rect : last";
        let expected = [
            "1 frame : A",
            " 4 frame 10,0 : Bob's",
            "  5 text .b : Bob's $0 $",
            " 4 frame 20,0 : Zug",
            "  5 text  : Zug $0 $",
            " 8 rect : last",
        ];
        assert_eq!(read(script), expected);
        let lines = parse(script).unwrap().lines;
        assert_eq!(lines[0].inside[1].row, Some(7));
        assert_eq!(wrong("* a").0, 1);
        assert_eq!(wrong("rect $1\n* a\n text : b").0, 2);
        // Values that nobody asked for would be lost, and rows inside would leave a `$1`.
        assert_eq!(wrong("text : $1\n* a|b").0, 2);
        assert_eq!(wrong("frame : $1\n text : $2\n * a|b").0, 3);
        // A block without values is only repeated.
        assert_eq!(read("rect : A\n*\n*"), ["1 rect : A", "1 rect : A"]);
    }

    #[test]
    fn braces_are_the_same_as_indentation() {
        let expected = ["1 frame : A", " 2 frame : B", "  3 text : x", " 4 rect : C"];
        let indented = read("frame : A\n frame : B\n  text : x\n rect : C");
        assert_eq!(indented, expected);
        let braces = read("frame : A {\nframe : B {\ntext : x\n}\nrect : C\n}");
        let without_numbers = |lines: Vec<String>| -> Vec<String> {
            let lines = lines.iter();
            lines
                .map(|line| line.replace(|c: char| c.is_ascii_digit(), ""))
                .collect()
        };
        assert_eq!(without_numbers(braces), without_numbers(indented));
        // One that is missing or too much is no reason to lose the script.
        for script in ["frame : A {\n text : x", "frame : A {\n text : x\n}\n}"] {
            let parsed = parse(script).unwrap();
            assert_eq!(
                texts(&parsed.lines),
                ["1 frame : A", " 2 text : x"],
                "{script}"
            );
            assert_eq!(parsed.notes.len(), 1, "{script}");
        }
    }

    #[test]
    fn numbers_grow_and_values_are_listed() {
        assert_eq!(
            read("text 8,40+28 : $1\n* a\n* b\n* c"),
            ["1 text 8,40 : a", "1 text 8,68 : b", "1 text 8,96 : c"]
        );
        assert_eq!(
            read("rect 0|50,8,40,40 #FFF|#000 : A|B"),
            ["1 rect 0,8,40,40 #FFF : A", "1 rect 50,8,40,40 #000 : B"]
        );
        // In a text, it is only a sign.
        assert_eq!(read("text 0,0 : a|b"), ["1 text 0,0 : a|b"]);
        assert_eq!(read("vars T a,b\n x 1|2")[1], " 2 x 1|2");
        assert_eq!(wrong("text : a\nrect 0|50,0|1|2 : A").0, 2);
        assert_eq!(
            read("text 8,40+28 14 : a|b"),
            ["1 text 8,40 14 : a", "1 text 8,68 14 : b"]
        );
    }

    #[test]
    fn a_small_script_cannot_become_a_huge_one() {
        let rows = |indent: &str| format!("{indent}*\n").repeat(200);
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
        let first = name_first("frame 0,0 : Card \\n b @card", false);
        assert_eq!(first, "frame 0,0 @card : Card \\n b");
        assert_eq!(name_first("page : Late @late", false), "page @late : Late");
        assert_eq!(
            name_first("text 0,0 : mail @bob", false),
            "text 0,0 : mail @bob"
        );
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
