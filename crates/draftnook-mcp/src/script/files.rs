//! The files and pictures of a script. They are read before the app has to do anything, because
//! this can take a while.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use draftnook_import::Import;
use serde_json::json;

use super::layers::without_keys;
use super::parse::{Line, Read, cut, has_quotes, plain, split, words};
use super::request;
use crate::imports::{AddImage, ImportSvg};
use crate::scene::read_asset;

#[derive(Default)]
pub(super) struct Files(BTreeMap<String, Result<Import, String>>);

/// The same file with another name is another import.
pub(super) fn key(name: &str, source: &str) -> String {
    format!("{name}\n{source}")
}

impl Files {
    /// An error belongs to its line, and the others still work. So it is kept until then.
    /// A line `dir /abs/path` names the folder as well.
    pub fn read(lines: &[Line], folder: Option<&Path>) -> Self {
        let mut files = Self::default();
        let own = lines.iter().find(|line| line.first_word() == "dir");
        let own = own.map(|line| PathBuf::from(plain(line.rest())));
        files.add(lines, own.as_deref().or(folder), &mut 0);
        files
    }

    fn add(&mut self, lines: &[Line], folder: Option<&Path>, bytes: &mut u64) {
        for line in lines {
            // Whatever is wrong with the line itself is found again when it runs.
            match line.first_word() {
                _ if is_file(line) => {
                    if let Ok((file, name)) = file_parts(line) {
                        self.insert(key(&name, &file), || {
                            read_asset(folder, &file, &name, bytes)
                        });
                    }
                }
                "svg" => {
                    if let Ok(svg) = svg_parts(line) {
                        let new = json!({ "svg": svg.markup, "name": svg.name });
                        self.insert(key(&svg.name, svg.markup), || {
                            request::<ImportSvg>(new)?.read()
                        });
                    }
                }
                "image" => {
                    if let Ok((source, name)) = image_parts(line) {
                        let new = image_request(&source, &name);
                        self.insert(key(&name, &source), || request::<AddImage>(new)?.read());
                    }
                }
                _ => self.add(&line.inside, folder, bytes),
            }
        }
    }

    fn insert(&mut self, key: String, read: impl FnOnce() -> Result<Import, String>) {
        self.0.entry(key).or_insert_with(read);
    }

    pub fn get(&self, key: &str) -> Result<&Import, String> {
        let file = self.0.get(key).ok_or("this file was not read")?;
        file.as_ref().map_err(Clone::clone)
    }
}

/// `file "a.svg" 0,0`, or only `a.svg 0,0`.
pub(super) fn is_file(line: &Line) -> bool {
    let word = split(&line.text, ' ')[0];
    let ending = plain(word).to_lowercase();
    let ending = ending.rsplit_once('.').map(|(_, ending)| ending.to_owned());
    let is_name = !word.contains(['=', ',', '#']) || has_quotes(word);
    line.first_word() == "file"
        || is_name
            && ending
                .is_some_and(|ending| matches!(&*ending, "svg" | "png" | "jpg" | "jpeg" | "webp"))
}

/// `file "a.svg" 0,0,84,48 : name`. Without a name, it is that of the file.
pub(super) fn file_parts(line: &Line) -> Read<(String, String)> {
    let (head, name) = cut(&line.text);
    let (mut words, _) = without_keys(words(head)?);
    if line.first_word() == "file" {
        words.remove(0);
    }
    let file = words.iter().find(|word| !word.starts_with("in="));
    let file = plain(file.ok_or("use: file \"a.svg\" [x,y,w,h] : name")?);
    let stem = file
        .rsplit_once('.')
        .map_or(file.as_str(), |(stem, _)| stem);
    let name = name.unwrap_or_else(|| stem.to_owned());
    Ok((file, name))
}

/// `image "/abs/path.png" 0,0 : name`, or `data=` and Base64.
pub(super) fn image_parts(line: &Line) -> Read<(String, String)> {
    let (head, name) = cut(line.rest());
    let (words, _) = without_keys(words(head)?);
    let mut words = words.iter();
    let source = words.find(|word| !word.starts_with("in=") && !word.starts_with("index="));
    let source = source.ok_or("use: image \"/abs/path.png\" x,y,w,h : name")?;
    Ok((plain(source), name.unwrap_or_else(|| "Image".to_owned())))
}

pub(super) fn image_request(source: &str, name: &str) -> serde_json::Value {
    match source.strip_prefix("data=") {
        Some(data) => json!({ "data": plain(data), "name": name }),
        None => json!({ "path": source, "name": name }),
    }
}

pub(super) struct Svg<'a> {
    pub words: Vec<String>,
    pub name: String,
    pub markup: &'a str,
}

/// `svg 0,0 name=Icon <svg ...>`
pub(super) fn svg_parts(line: &Line) -> Read<Svg<'_>> {
    let rest = line.rest();
    let start = rest.find('<').ok_or("use: svg x,y name=N <svg ...>")?;
    let (head, markup) = rest.split_at(start);
    let (head, text) = cut(head.trim_end());
    let mut words = words(head)?;
    let mut name = text.filter(|text| !text.is_empty());
    words.retain(|word| match word.strip_prefix("name=") {
        Some(own) => {
            name = Some(plain(own));
            false
        }
        None => true,
    });
    if words.iter().any(|word| has_quotes(word)) {
        return Err("use: svg x,y name=N <svg ...>".into());
    }
    Ok(Svg {
        words,
        name: name.unwrap_or_else(|| "Icon".to_owned()),
        markup,
    })
}
