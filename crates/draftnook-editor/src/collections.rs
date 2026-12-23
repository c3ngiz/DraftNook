//! Changing the variables themselves. Everything replaces the whole list, see
//! `Op::SetCollections`.

use draftnook_doc::{
    Collection, CollectionId, Document, Mode, ModeId, Op, Variable, VariableId, VariableKind,
    VariableValue,
};

use crate::Editor;

impl Editor {
    /// The variables after a change, as an operation.
    fn with_collections(&self, change: impl FnOnce(&mut Vec<Collection>)) -> Vec<Op> {
        let mut collections = self.document.collections().to_vec();
        change(&mut collections);
        if collections == self.document.collections() {
            return vec![];
        }
        vec![Op::SetCollections(collections)]
    }

    /// Takes over the variables of a changed copy of this document.
    pub fn take_collections(&mut self, copy: &Document) {
        self.source.reserve_ids_of(copy);
        let mut collections = copy.collections().to_vec();
        for collection in &mut collections {
            keep_groups_together(&mut collection.variables);
        }
        self.commit(vec![Op::SetCollections(collections)]);
    }

    fn change_collection(&mut self, id: CollectionId, change: impl FnOnce(&mut Collection)) {
        let ops = self.with_collections(|all| {
            all.iter_mut().find(|all| all.id == id).map(change);
        });
        self.commit(ops);
    }

    pub fn add_collection(&mut self) -> CollectionId {
        let id = self.source.reserve_collection_id();
        let mode = Mode {
            id: self.source.reserve_mode_id(),
            name: "Mode 1".to_owned(),
        };
        let number = self.document.collections().len() + 1;
        let ops = self.with_collections(|all| {
            all.push(Collection {
                id,
                name: format!("Collection {number}"),
                modes: vec![mode],
                variables: vec![],
            });
        });
        self.commit(ops);
        id
    }

    pub fn rename_collection(&mut self, id: CollectionId, name: &str) {
        let name = name.trim().to_owned();
        if !name.is_empty() {
            self.change_collection(id, |collection| collection.name = name);
        }
    }

    /// The new mode starts with the values of the last one.
    pub fn add_mode(&mut self, collection: CollectionId) {
        let id = self.source.reserve_mode_id();
        self.change_collection(collection, |collection| {
            let last = collection.modes.last().map(|mode| mode.id);
            let name = format!("Mode {}", collection.modes.len() + 1);
            collection.modes.push(Mode { id, name });
            for variable in &mut collection.variables {
                let value = last.and_then(|last| variable.values.get(&last)).cloned();
                let value = value.unwrap_or(variable.kind.default_value());
                variable.values.insert(id, value);
            }
        });
    }

    pub fn rename_mode(&mut self, collection: CollectionId, mode: ModeId, name: &str) {
        let name = name.trim().to_owned();
        self.change_collection(collection, |collection| {
            let mut modes = collection.modes.iter_mut();
            if let Some(mode) = modes.find(|other| other.id == mode && !name.is_empty()) {
                mode.name = name;
            }
        });
    }

    pub fn add_variable(&mut self, collection: CollectionId, kind: VariableKind) {
        let id = self.source.reserve_variable_id();
        let start = match kind {
            VariableKind::Color => "color",
            VariableKind::Number => "number",
            VariableKind::Text => "text",
            VariableKind::Boolean => "boolean",
        };
        self.change_collection(collection, |collection| {
            let is_free = |name: &String| collection.variables.iter().all(|all| all.name != *name);
            let mut names = (1..).map(|number| format!("{start} {number}"));
            let name = names.find(is_free).unwrap_or_default();
            let modes = collection.modes.iter();
            let values = modes.map(|mode| (mode.id, kind.default_value()));
            collection.variables.push(Variable {
                id,
                name,
                kind,
                values: values.collect(),
            });
            keep_groups_together(&mut collection.variables);
        });
    }

    /// Returns false if the name is taken.
    pub fn rename_variable(&mut self, id: VariableId, name: &str) -> bool {
        let name = name.trim().to_owned();
        let Some(collection) = self.collection_of(id) else {
            return false;
        };
        let mut others = collection.variables.iter().filter(|other| other.id != id);
        if name.is_empty() || others.any(|other| other.name == name) {
            return false;
        }
        let collection = collection.id;
        self.change_collection(collection, |collection| {
            let variables = &mut collection.variables;
            if let Some(variable) = variables.iter_mut().find(|other| other.id == id) {
                variable.name = name;
            }
            keep_groups_together(variables);
        });
        true
    }

    /// `index` counts without the moved variable.
    pub fn move_variable(&mut self, id: VariableId, index: usize) {
        let Some(collection) = self.collection_of(id).map(|all| all.id) else {
            return;
        };
        self.change_collection(collection, |collection| {
            let variables = &mut collection.variables;
            if let Some(old) = variables.iter().position(|other| other.id == id) {
                let variable = variables.remove(old);
                variables.insert(index.min(variables.len()), variable);
                keep_groups_together(variables);
            }
        });
    }

    /// The operations that give a variable another value in one mode.
    pub fn set_value(&self, id: VariableId, mode: ModeId, value: VariableValue) -> Vec<Op> {
        self.with_collections(|all| {
            let mut variables = all.iter_mut().flat_map(|all| &mut all.variables);
            if let Some(variable) = variables.find(|variable| variable.id == id) {
                variable.values.insert(mode, value);
            }
        })
    }

    pub fn collection_of(&self, id: VariableId) -> Option<&Collection> {
        let mut all = self.document.collections().iter();
        all.find(|all| all.variables.iter().any(|variable| variable.id == id))
    }
}

/// The part of a name before the last `/`.
pub fn group_of(name: &str) -> &str {
    name.rsplit_once('/').map_or("", |(group, _)| group)
}

/// Groups stay in the order of their first variable.
pub fn keep_groups_together(variables: &mut [Variable]) {
    let mut groups: Vec<String> = vec![];
    for variable in variables.iter() {
        let group = group_of(&variable.name);
        if !groups.iter().any(|other| other == group) {
            groups.push(group.to_owned());
        }
    }
    variables.sort_by_key(|variable| {
        let group = group_of(&variable.name);
        groups.iter().position(|other| other == group)
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Command;
    use draftnook_doc::{Color, Document, Modes};

    fn names(editor: &Editor) -> Vec<&str> {
        let variables = &editor.document.collections()[0].variables;
        variables.iter().map(|all| all.name.as_str()).collect()
    }

    #[test]
    fn variables_stay_in_their_groups() {
        let mut editor = Editor::new(Document::new());
        let colors = editor.add_collection();
        for _ in 0..4 {
            editor.add_variable(colors, VariableKind::Color);
        }
        let ids: Vec<_> = editor.document.collections()[0]
            .variables
            .iter()
            .map(|variable| variable.id)
            .collect();
        for (id, name) in ids
            .iter()
            .zip(["surface/a", "text/a", "surface/b", "text/b"])
        {
            assert!(editor.rename_variable(*id, name));
        }
        assert_eq!(
            names(&editor),
            ["surface/a", "surface/b", "text/a", "text/b"]
        );
        // Taken, empty, or free because it is in another group.
        assert!(!editor.rename_variable(ids[0], "surface/b"));
        assert!(!editor.rename_variable(ids[0], " "));
        assert!(editor.rename_variable(ids[0], "text/c"));
        assert_eq!(names(&editor), ["text/c", "text/a", "text/b", "surface/b"]);
        editor.move_variable(ids[2], 0);
        editor.move_variable(ids[3], 1);
        assert_eq!(names(&editor), ["surface/b", "text/b", "text/c", "text/a"]);
        editor.run(Command::Undo);
        assert_eq!(names(&editor), ["surface/b", "text/c", "text/a", "text/b"]);
    }

    #[test]
    fn a_new_mode_starts_as_a_copy() {
        let mut editor = Editor::new(Document::new());
        let colors = editor.add_collection();
        editor.add_variable(colors, VariableKind::Color);
        let light = editor.document.collections()[0].clone();
        let id = light.variables[0].id;
        let red = VariableValue::Color(Color::hex(0xFF0000));
        editor.commit(editor.set_value(id, light.modes[0].id, red.clone()));
        editor.add_mode(colors);
        let dark = editor.document.collections()[0].modes[1].id;
        editor.rename_mode(colors, dark, "Dark");
        let modes = Modes::from([(colors, dark)]);
        assert_eq!(editor.document.variable_value(id, &modes), Some(&red));
        // A new variable has a value in both.
        editor.add_variable(colors, VariableKind::Number);
        assert_eq!(names(&editor), ["color 1", "number 1"]);
        assert_eq!(editor.document.collections()[0].modes[1].name, "Dark");
    }
}
