//! Finds commands by a few letters of their names.

use crate::{COMMANDS, Command, Editor};

impl Editor {
    /// Commands that are possible now, the best match first. Equally good ones are in
    /// the order of `recent`, and then of the table.
    pub fn find_commands(&self, query: &str, recent: &[Command]) -> Vec<Command> {
        let query = query.trim().to_lowercase();
        let commands = COMMANDS.iter().map(|info| info.command);
        let mut found: Vec<_> = commands
            .filter(|command| self.is_enabled(*command) && *command != Command::Palette)
            .filter_map(|command| Some((score(command.info().name, &query)?, command)))
            .collect();
        found.sort_by_key(|(score, command)| {
            let place = recent.iter().position(|other| other == command);
            (*score, place.unwrap_or(usize::MAX))
        });
        found.into_iter().map(|(_, command)| command).collect()
    }
}

/// Lower is better. `None` if the letters are not in the name in this order.
fn score(name: &str, query: &str) -> Option<u8> {
    let name = name.to_lowercase();
    if let Some(at) = name.find(query) {
        let is_word = name[..at].ends_with(' ');
        return Some(match at {
            0 => 0,
            _ if is_word => 1,
            _ => 2,
        });
    }
    let first_letters: String = name
        .split(' ')
        .filter_map(|word| word.chars().next())
        .collect();
    if first_letters.starts_with(query) {
        return Some(1);
    }
    let mut rest = name.chars();
    let has_all = query
        .chars()
        .all(|letter| rest.any(|other| other == letter));
    has_all.then_some(3)
}

#[cfg(test)]
mod tests {
    use super::*;
    use draftnook_doc::sample;

    #[test]
    fn word_beginnings_come_first() {
        assert_eq!(score("Duplicate", "dup"), Some(0));
        assert_eq!(score("Paste properties", "prop"), Some(1));
        assert_eq!(score("Bring to front", "btf"), Some(1));
        assert_eq!(score("Ungroup", "group"), Some(2));
        assert_eq!(score("Tidy up", "dp"), Some(3));
        assert_eq!(score("Tidy up", "pd"), None);
    }

    #[test]
    fn only_possible_commands_are_found_and_recent_ones_first() {
        let mut editor = Editor::new(sample::cards(5));
        assert!(
            !editor
                .find_commands("dup", &[])
                .contains(&Command::Duplicate)
        );
        editor.select(editor.scene().items[0].node);
        assert_eq!(editor.find_commands(" DUP", &[])[0], Command::Duplicate);
        assert_eq!(editor.find_commands("", &[])[0], Command::NewFile);
        let recent = [Command::Delete, Command::Copy];
        assert_eq!(editor.find_commands("", &recent)[..2], recent);
        // A better match still wins.
        assert_eq!(editor.find_commands("cop", &recent)[0], Command::Copy);
        assert_eq!(editor.find_commands("xyz", &recent), []);
    }
}
