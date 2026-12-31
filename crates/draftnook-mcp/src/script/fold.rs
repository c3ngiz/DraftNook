//! Writes a tree of layers in few words. Neighbours that look alike become one block with a row
//! for each, and looks that repeat become a style.

use std::collections::BTreeMap;

use super::lines::number;

/// The parts of a line, by what they are about.
type Parts = Vec<(String, String)>;

/// The styles, by the look that they replace.
type Styles = BTreeMap<String, String>;

pub(super) struct Layer {
    pub id: String,
    pub kind: String,
    pub parts: Parts,
    /// What a click and the other triggers do.
    pub links: Vec<String>,
    pub inside: Vec<Layer>,
}

impl Layer {
    /// A line that is no layer.
    pub fn note(text: String) -> Self {
        Self {
            id: text,
            kind: String::new(),
            parts: vec![],
            links: vec![],
            inside: vec![],
        }
    }

    pub fn part(&self, name: &str) -> &str {
        part(&self.parts, name)
    }

    pub fn text(&self) -> String {
        self.line(&Styles::new())
    }

    fn line(&self, styles: &Styles) -> String {
        let head = match self.kind.is_empty() {
            true => self.id.clone(),
            false => format!("{} {}", self.id, self.kind),
        };
        line(&head, &self.parts, styles)
    }

    /// The layer and all inside, with the depth of each.
    fn flat(&self, depth: usize) -> Vec<(usize, &Self)> {
        let inside = self.inside.iter().flat_map(|layer| layer.flat(depth + 1));
        [(depth, self)].into_iter().chain(inside).collect()
    }

    /// The kinds of all layers. Only equal ones can share a block.
    fn shape(&self) -> String {
        let inside: Vec<_> = self.inside.iter().map(Self::shape).collect();
        format!("{}({})", self.kind, inside.join(","))
    }
}

fn part<'a>(parts: &'a [(String, String)], name: &str) -> &'a str {
    let part = parts.iter().find(|(other, _)| other == name);
    part.map_or("", |(_, text)| text)
}

/// Where a part is in its line.
fn rank(name: &str) -> usize {
    const FIRST: [&str; 5] = ["place", "size", "w", "h", "look"];
    const LAST: [&str; 4] = ["also", "inside", "name", "tail"];
    let last = LAST.iter().position(|other| *other == name);
    let first = FIRST.iter().position(|other| *other == name);
    first.or(last.map(|at| at + 10)).unwrap_or(FIRST.len())
}

fn line(head: &str, parts: &[(String, String)], styles: &Styles) -> String {
    let mut parts: Vec<_> = parts.iter().filter(|(_, text)| !text.is_empty()).collect();
    parts.sort_by_key(|(name, _)| rank(name));
    let mut line = head.to_owned();
    for (name, text) in parts {
        if !line.is_empty() {
            line.push(' ');
        }
        match &**name {
            "tail" => line += &format!(": {text}"),
            "look" => line += styles.get(text).unwrap_or(text),
            _ => line += text,
        }
    }
    line
}

/// About how many tokens a text has. Good enough to choose between two ways to write the same.
fn cost(text: &str) -> usize {
    #[derive(PartialEq)]
    enum Sort {
        Letters,
        Digits,
        Signs,
        Space,
    }
    let sort = |c: char| match c {
        c if c.is_alphabetic() || c == '_' => Sort::Letters,
        c if c.is_ascii_digit() => Sort::Digits,
        c if c.is_whitespace() => Sort::Space,
        _ => Sort::Signs,
    };
    let chars: Vec<_> = text.chars().collect();
    let parts = chars.chunk_by(|a, b| sort(*a) == sort(*b));
    let costs = parts.map(|part| match sort(part[0]) {
        Sort::Letters if part.iter().all(char::is_ascii) => part.len().div_ceil(7),
        Sort::Letters => part.len().div_ceil(4),
        Sort::Digits => part.len().div_ceil(3),
        Sort::Signs => part.len().div_ceil(2),
        Sort::Space => 0,
    });
    costs.sum()
}

fn cost_of(lines: &[String]) -> usize {
    lines.iter().map(|line| cost(line) + 1).sum()
}

/// The values of one `$1` for each row.
struct Column {
    is_look: bool,
    values: Vec<String>,
}

/// Layers of the same shape: their common lines, and what is different in each.
struct Block {
    depth: usize,
    lines: Vec<(usize, String, Parts)>,
    ids: Vec<String>,
    columns: Vec<Column>,
    /// What is different in one row only.
    exceptions: Vec<(String, Parts)>,
}

impl Block {
    /// `None` if the layers do not fit together.
    fn new(layers: &[Layer], depth: usize) -> Option<Self> {
        let all: Vec<_> = layers.iter().map(|layer| layer.flat(depth)).collect();
        let is_plain = |layer: &Layer| {
            layer.links.is_empty()
                && !layer.kind.is_empty()
                && layer.id.len() < 10
                && layer.id.bytes().all(|b| b.is_ascii_digit())
        };
        if !all.iter().flatten().all(|(_, layer)| is_plain(layer)) {
            return None;
        }
        let mut block = Self {
            depth,
            lines: vec![],
            ids: layers.iter().map(|layer| layer.id.clone()).collect(),
            columns: vec![],
            exceptions: vec![],
        };
        for (index, (depth, first)) in all.first()?.iter().enumerate() {
            let same: Option<Vec<&Layer>> = all.iter().map(|row| Some(row.get(index)?.1)).collect();
            let same = same?;
            let head = match index {
                0 => first.kind.clone(),
                _ => format!("{} {}", block.head(&same), first.kind),
            };
            let mut names: Vec<&str> = vec![];
            for (name, _) in same.iter().flat_map(|layer| &layer.parts) {
                if !names.contains(&&**name) {
                    names.push(name);
                }
            }
            names.sort_by_key(|name| rank(name));
            let mut parts = vec![];
            for name in names {
                let values: Vec<_> = same.iter().map(|layer| layer.part(name)).collect();
                parts.push((name.to_owned(), block.common(name, &values, &same)?));
            }
            block.lines.push((*depth, head, parts));
        }
        let cells = block.columns.iter().flat_map(|column| &column.values);
        let is_clean = block.columns.len() <= 9 && cells.clone().all(|cell| cell.trim() == cell);
        is_clean.then_some(block)
    }

    /// `+2` where the ID is always 2 more than that of the row.
    fn head(&mut self, layers: &[&Layer]) -> String {
        let ids = self.ids.iter().zip(layers);
        let mut distances = ids.map(|(row, layer)| {
            let [row, id] = [row, &layer.id].map(|id| id.parse::<i64>().unwrap_or_default());
            id - row
        });
        let first = distances.next().unwrap_or_default();
        if first >= 0 && distances.all(|distance| distance == first) {
            return format!("+{first}");
        }
        let ids: Vec<_> = layers.iter().map(|layer| layer.id.as_str()).collect();
        self.column(&ids, false)
    }

    fn column(&mut self, values: &[&str], is_look: bool) -> String {
        let known = self
            .columns
            .iter()
            .position(|column| column.is_look == is_look && column.values == values);
        let index = known.unwrap_or_else(|| {
            let values = values.iter().map(|value| (*value).to_owned()).collect();
            self.columns.push(Column { is_look, values });
            self.columns.len() - 1
        });
        format!("${}", index + 1)
    }

    /// What all rows have in this part, with `$1` where they are different.
    fn common(&mut self, name: &str, values: &[&str], layers: &[&Layer]) -> Option<String> {
        if values
            .iter()
            .any(|value| value.contains('|') || has_place_holder(value))
        {
            return None;
        }
        let first = *values.first()?;
        if values.iter().all(|value| *value == first) {
            return Some(first.to_owned());
        }
        let count = first.split(',').count();
        if name == "place" && values.iter().all(|value| value.split(',').count() == count) {
            let numbers = (0..count).map(|at| {
                let numbers = values.iter().map(|value| value.split(',').nth(at));
                let numbers: Vec<_> = numbers.map(Option::unwrap_or_default).collect();
                match numbers.iter().all(|number| *number == numbers[0]) {
                    true => numbers[0].to_owned(),
                    false => steps(&numbers).unwrap_or_else(|| self.column(&numbers, false)),
                }
            });
            let numbers: Vec<_> = numbers.collect();
            return Some(numbers.join(","));
        }
        if let Some((text, different)) = self.pattern(name, values) {
            if let Some(row) = different {
                let id = &layers[row].id;
                let new = (name.to_owned(), values[row].to_owned());
                match self.exceptions.iter_mut().find(|(other, _)| other == id) {
                    Some((_, parts)) => parts.push(new),
                    None => self.exceptions.push((id.clone(), vec![new])),
                }
            }
            return Some(text);
        }
        let start = match name {
            "look" | "place" | "inside" => 0,
            "tail" if values.iter().all(|value| !value.is_empty()) => {
                let is_common = |end: &usize| {
                    let start = first.get(..*end);
                    start.is_some_and(|start| values.iter().all(|value| value.starts_with(start)))
                };
                let words = first.match_indices(' ').map(|(at, _)| at + 1);
                words.take_while(is_common).last().unwrap_or_default()
            }
            "tail" => 0,
            _ => {
                let start = first.find('=').map_or(0, |at| at + 1);
                let is_common = values
                    .iter()
                    .all(|value| value.starts_with(&first[..start]));
                if is_common { start } else { 0 }
            }
        };
        let ends: Vec<_> = values.iter().map(|value| &value[start..]).collect();
        Some(format!(
            "{}{}",
            &first[..start],
            self.column(&ends, name == "look")
        ))
    }

    /// Something like `$1` or `Stop $1` that is right for all rows, or for all but one of many.
    fn pattern(&self, name: &str, values: &[&str]) -> Option<(String, Option<usize>)> {
        let is_text = name == "tail";
        // A row can only be corrected by a word that a script could have as well.
        let can_differ = values.len() > 3
            && !matches!(name, "also" | "inside")
            && !name.starts_with("value ")
            && !name.starts_with("mode=");
        let mut found: Vec<(String, Option<usize>)> = vec![];
        let mut check = |text: String, value: &dyn Fn(usize) -> String| {
            let mut different = (0..values.len()).filter(|row| values[*row] != value(*row));
            match (different.next(), different.next()) {
                (None, _) => found.push((text, None)),
                (Some(row), None) if can_differ && !values[row].is_empty() => {
                    found.push((text, Some(row)));
                }
                _ => {}
            }
        };
        // All but one of at least four are equal: then it is one of the first two.
        for value in values.iter().take(2) {
            check((*value).to_owned(), &|_| (*value).to_owned());
        }
        let columns = self.columns.iter().enumerate();
        for (index, column) in columns.filter(|(_, column)| column.is_look == (name == "look")) {
            if !is_text {
                check(format!("${}", index + 1), &|row| column.values[row].clone());
                continue;
            }
            for (row, value) in values.iter().enumerate().take(2) {
                let cell = &column.values[row];
                let Some(at) = value.find(cell.as_str()).filter(|_| !cell.is_empty()) else {
                    continue;
                };
                let (before, after) = (&value[..at], &value[at + cell.len()..]);
                // `$$1` could be a price, and `$12` another column.
                if !before.ends_with('$') && !after.starts_with(|c: char| c.is_ascii_digit()) {
                    check(format!("{before}${}{after}", index + 1), &|row| {
                        format!("{before}{}{after}", column.values[row])
                    });
                }
            }
        }
        found.sort_by_key(|(_, different)| different.is_some());
        found.into_iter().next()
    }

    fn text(&self, styles: &Styles) -> Vec<String> {
        let indented = |depth: usize, text: String| " ".repeat(depth) + &text;
        let lines = self.lines.iter();
        let mut all: Vec<_> = lines
            .map(|(depth, head, parts)| indented(*depth, line(head, parts, styles)))
            .collect();
        for (row, id) in self.ids.iter().enumerate() {
            let cells = self.columns.iter().map(|column| {
                let cell = &column.values[row];
                let style = styles.get(cell).filter(|_| column.is_look);
                style.unwrap_or(cell).as_str()
            });
            let cells: Vec<_> = [id.as_str()].into_iter().chain(cells).collect();
            all.push(cells.join("|").trim_end_matches('|').to_owned());
        }
        for (id, parts) in &self.exceptions {
            all.push(indented(self.depth, line(id, parts, styles)));
        }
        all
    }

    fn looks(&self) -> impl Iterator<Item = &str> {
        let lines = self.lines.iter().map(|(_, _, parts)| parts);
        let lines = lines.chain(self.exceptions.iter().map(|(_, parts)| parts));
        let columns = self.columns.iter().filter(|column| column.is_look);
        let cells = columns
            .flat_map(|column| &column.values)
            .map(String::as_str);
        lines.map(|parts| part(parts, "look")).chain(cells)
    }
}

/// Whether a text has something like `$1`, which would look like a column.
fn has_place_holder(text: &str) -> bool {
    let mut two = text.as_bytes().windows(2);
    two.any(|two| two[0] == b'$' && two[1].is_ascii_digit())
}

/// `104+68n` for 104, 172, 240 and so on.
fn steps(numbers: &[&str]) -> Option<String> {
    let parsed: Option<Vec<f64>> = numbers.iter().map(|text| text.parse().ok()).collect();
    let parsed = parsed.filter(|all| all.len() > 2)?;
    let step = ((parsed[1] - parsed[0]) * 100.0).round() / 100.0;
    let mut all = numbers.iter().enumerate();
    let is_even = all.all(|(index, text)| number(parsed[0] + step * index as f64) == **text);
    let sign = if step < 0.0 { "" } else { "+" };
    (step != 0.0 && is_even).then(|| format!("{}{sign}{}n", numbers[0], number(step)))
}

enum Piece<'a> {
    Layer(usize, &'a Layer),
    Block(Block),
}

impl Piece<'_> {
    fn text(&self, styles: &Styles) -> Vec<String> {
        match self {
            Self::Layer(depth, layer) => {
                let links = layer.links.iter().map(|link| " ".repeat(depth + 1) + link);
                let own = " ".repeat(*depth) + &layer.line(styles);
                [own].into_iter().chain(links).collect()
            }
            Self::Block(block) => block.text(styles),
        }
    }
}

/// The cheapest way to write these siblings: alone, or as blocks.
fn siblings<'a>(layers: &'a [Layer], depth: usize, styles: &Styles) -> (usize, Vec<Piece<'a>>) {
    let mut single: Vec<_> = layers
        .iter()
        .map(|layer| {
            let own = Piece::Layer(depth, layer);
            let (cost, mut inside) = siblings(&layer.inside, depth + 1, styles);
            let cost = cost + cost_of(&own.text(styles));
            inside.insert(0, own);
            (cost, inside)
        })
        .collect();
    let shapes: Vec<_> = layers.iter().map(Layer::shape).collect();
    // From the end: how much the rest costs, and the block that starts at each layer.
    let mut costs = vec![0; layers.len() + 1];
    let mut blocks: Vec<Option<Block>> = vec![];
    for start in (0..layers.len()).rev() {
        costs[start] = single[start].0 + costs[start + 1];
        let mut best = None;
        let same = shapes[start..]
            .iter()
            .take_while(|shape| **shape == shapes[start]);
        let longest = same.count();
        // Not all lengths, because a long list would take too long.
        let lengths = (2..=longest)
            .filter(|length| *length <= 8 || *length == longest || length.is_power_of_two());
        for length in lengths {
            let end = start + length;
            let Some(block) = Block::new(&layers[start..end], depth) else {
                continue;
            };
            let cost = cost_of(&block.text(styles)) + costs[end];
            if cost < costs[start] {
                costs[start] = cost;
                best = Some(block);
            }
        }
        blocks.push(best);
    }
    blocks.reverse();
    let mut pieces = vec![];
    let mut skipped = 0;
    for (block, single) in blocks.into_iter().zip(&mut single) {
        if skipped > 0 {
            skipped -= 1;
            continue;
        }
        match block {
            Some(block) => {
                skipped = block.ids.len() - 1;
                pieces.push(Piece::Block(block));
            }
            None => pieces.append(&mut single.1),
        }
    }
    (costs[0], pieces)
}

/// Those that save more words than their line costs.
fn useful_styles(pieces: &[Piece]) -> Styles {
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for piece in pieces {
        let looks: Vec<_> = match piece {
            Piece::Layer(_, layer) => vec![layer.part("look")],
            Piece::Block(block) => block.looks().collect(),
        };
        for look in looks.into_iter().filter(|look| !look.contains("$1")) {
            *counts.entry(look).or_default() += 1;
        }
    }
    let gains = counts.into_iter().filter_map(|(look, count)| {
        let saved = count * cost(look).saturating_sub(2);
        let gain = saved.checked_sub(cost(look) + 3)?;
        (gain > 0).then_some((gain, look))
    });
    let mut gains: Vec<_> = gains.collect();
    gains.sort_by_key(|(gain, _)| std::cmp::Reverse(*gain));
    let styles = gains.into_iter().zip('a'..='z');
    styles
        .map(|((_, look), name)| (look.to_owned(), format!(".{name}")))
        .collect()
}

pub(super) fn tree(root: &Layer) -> String {
    let all = root.flat(0);
    let looks = all.iter().map(|(_, layer)| layer.part("look"));
    let looks = looks.filter(|look| cost(look) > 2);
    let mut best: Option<(usize, String)> = None;
    // Blocks and styles depend on each other, so it starts with none and with all styles.
    let all_styles = looks
        .map(|look| (look.to_owned(), ".a".to_owned()))
        .collect();
    for mut styles in [Styles::new(), all_styles] {
        for _ in 0..3 {
            let (_, inside) = siblings(&root.inside, 1, &styles);
            let mut pieces = vec![Piece::Layer(0, root)];
            pieces.extend(inside);
            styles = useful_styles(&pieces);
            let mut names: Vec<_> = styles.iter().map(|(look, name)| (name, look)).collect();
            names.sort();
            let names = names
                .into_iter()
                .map(|(name, look)| format!("{name} {look}"));
            let lines: Vec<_> = names
                .chain(pieces.iter().flat_map(|piece| piece.text(&styles)))
                .collect();
            let cost = cost_of(&lines);
            if best.as_ref().is_none_or(|(other, _)| cost < *other) {
                let blocks = pieces.iter().filter_map(|piece| match piece {
                    Piece::Block(block) => Some(block),
                    Piece::Layer(..) => None,
                });
                let about = blocks
                    .max_by_key(|block| block.columns.len().min(2))
                    .map(explained);
                let lines: Vec<_> = about.into_iter().chain(lines).collect();
                best = Some((cost, lines.join("\n")));
            }
        }
    }
    best.map_or(String::new(), |(_, text)| text)
}

/// How to read the rows, with an example of the tree.
fn explained(block: &Block) -> String {
    let id = block.ids.first().map_or("", |id| id);
    let mut text = format!("(rows below a block: {id}|a|b = layer {id}, $1=a, $2=b");
    let heads = block
        .lines
        .iter()
        .filter_map(|(_, head, _)| head.strip_prefix('+'));
    if let Some((distance, id)) = heads
        .filter_map(|head| head.split(' ').next()?.parse::<u64>().ok())
        .find_map(|distance| Some((distance, id.parse::<u64>().ok()? + distance)))
    {
        text += &format!("; +{distance} = layer {id}");
    }
    let mut places = block.lines.iter().map(|(_, _, parts)| part(parts, "place"));
    if places.any(|place| place.ends_with('n') || place.contains("n,")) {
        text += "; 8+20n = 8, 28, 48";
    }
    text + ")"
}
