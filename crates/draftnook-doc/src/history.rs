//! Undo and redo. For every step, the operations that take it back are kept.

use std::mem::discriminant;

use crate::{Document, Op, OpError};

/// Undo and redo. Each step holds the operations that lead back, or forward again.
#[derive(Debug, Clone, Default)]
pub struct History {
    done: Vec<Step>,
    undone: Vec<Step>,
    last_number: u64,
}

/// A state that `History::rewind` can go back to.
#[derive(Debug, Clone)]
pub struct Mark {
    position: u64,
    undone: Vec<Step>,
}

#[derive(Debug, Clone)]
struct Step {
    /// Never used twice, so it identifies the state after this step.
    number: u64,
    ops: Vec<Op>,
}

impl History {
    /// Applies all operations as one step that can be undone. If one of them is not
    /// possible, none is applied. No operations make no step.
    pub fn commit(&mut self, document: &mut Document, ops: Vec<Op>) -> Result<(), OpError> {
        let reverse = apply_all(document, ops)?;
        if !reverse.is_empty() {
            self.last_number += 1;
            self.done.push(Step {
                number: self.last_number,
                ops: reverse,
            });
            self.undone.clear();
        }
        Ok(())
    }

    /// Identifies the current state. After undo and redo it is the same again. A file is
    /// unsaved if this differs from the position when it was saved.
    pub fn position(&self) -> u64 {
        self.done.last().map_or(0, |step| step.number)
    }

    /// How many undos take back the step with this number and all after it.
    pub fn undos_to(&self, number: u64) -> Option<usize> {
        // New steps always get a higher number, so they are in order.
        let index = self.done.binary_search_by_key(&number, |step| step.number);
        index.ok().map(|index| self.done.len() - index)
    }

    /// The positions that undo leads through. The last step comes first.
    pub fn steps(&self) -> impl Iterator<Item = u64> {
        self.done.iter().rev().map(|step| step.number)
    }

    pub fn can_undo(&self) -> bool {
        !self.done.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.undone.is_empty()
    }

    pub fn undo(&mut self, document: &mut Document) {
        step(document, &mut self.done, &mut self.undone);
    }

    /// Like `commit`, but makes the change part of the last step. While someone types,
    /// each key joins the step of the one before.
    pub fn amend(&mut self, document: &mut Document, ops: Vec<Op>) -> Result<(), OpError> {
        let Some(mut last) = self.done.pop() else {
            return self.commit(document, ops);
        };
        let result = apply_all(document, ops).map(|mut reverse| {
            // Undo only has to restore the oldest value of each property.
            reverse.retain(|op| !is_covered(op, &last.ops));
            reverse.append(&mut last.ops);
            last.ops = reverse;
            self.last_number += 1;
            last.number = self.last_number;
            self.undone.clear();
        });
        self.done.push(last);
        result
    }

    /// Takes back the last step as if it had never happened.
    pub fn revert(&mut self, document: &mut Document) {
        step(document, &mut self.done, &mut vec![]);
    }

    pub fn mark(&self) -> Mark {
        Mark {
            position: self.position(),
            undone: self.undone.clone(),
        }
    }

    /// Goes back to the mark as if nothing had happened since. Even redo works again.
    pub fn rewind(&mut self, document: &mut Document, mark: &Mark) {
        // After an undo there is nothing to take back.
        if self.position() <= mark.position {
            return;
        }
        while self.position() > mark.position {
            self.revert(document);
        }
        self.undone.clone_from(&mark.undone);
    }

    /// Makes one step of all since the mark. The state stays the same, and so does its number.
    pub fn join_since(&mut self, mark: &Mark) {
        let first = self
            .done
            .partition_point(|step| step.number <= mark.position);
        let steps = self.done.split_off(first);
        if let Some(number) = steps.last().map(|step| step.number) {
            // The last step has to be taken back first.
            let ops = steps.into_iter().rev().flat_map(|step| step.ops).collect();
            self.done.push(Step { number, ops });
        }
    }

    pub fn redo(&mut self, document: &mut Document) {
        step(document, &mut self.undone, &mut self.done);
    }
}

/// Takes the last step from one stack, applies it, and puts its reverse on the other.
fn step(document: &mut Document, from: &mut Vec<Step>, to: &mut Vec<Step>) {
    if let Some(Step { number, ops }) = from.pop() {
        let reverse = apply_all(document, ops);
        debug_assert!(reverse.is_ok(), "undo failed: {reverse:?}");
        to.extend(reverse.map(|ops| Step { number, ops }));
    }
}

/// Whether later operations overwrite what this one does.
fn is_covered(op: &Op, later: &[Op]) -> bool {
    let Op::Set { node, prop } = op else {
        return false;
    };
    later.iter().any(|other| match other {
        Op::Set {
            node: id,
            prop: new,
        } => id == node && discriminant(new) == discriminant(prop),
        Op::Remove { node: id } => id == node,
        _ => false,
    })
}

/// Returns the operations that undo everything, already in the order they need.
fn apply_all(document: &mut Document, ops: Vec<Op>) -> Result<Vec<Op>, OpError> {
    let mut reverse = Vec::with_capacity(ops.len());
    for op in ops {
        match document.apply(op) {
            Ok(undo) => reverse.push(undo),
            Err(error) => {
                for undo in reverse.into_iter().rev() {
                    let undone = document.apply(undo);
                    debug_assert!(undone.is_ok(), "rollback failed: {undone:?}");
                }
                return Err(error);
            }
        }
    }
    reverse.reverse();
    Ok(reverse)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Color, Node, NodeId, Parent, Prop, Subtree, Transform, sample};
    use kurbo::{Point, Rect};

    /// Numbers that look random but are the same in every run, so failures repeat.
    struct Numbers(u64);

    impl Numbers {
        fn below(&mut self, limit: usize) -> usize {
            self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005) + 1;
            (self.0 >> 33) as usize % limit
        }
    }

    fn random_op(document: &mut Document, numbers: &mut Numbers) -> Op {
        let page = document.pages()[0].id;
        let ids: Vec<NodeId> = document.nodes.keys().copied().collect();
        let node = ids[numbers.below(ids.len())];
        let parent = match numbers.below(3) {
            0 => Parent::Page(page),
            _ => Parent::Node(ids[numbers.below(ids.len())]),
        };
        let index = numbers.below(3);
        match numbers.below(5) {
            0 | 1 => {
                let rect = Rect::new(0.0, 0.0, 10.0, 10.0);
                let new = Node::rectangle(parent, "new", rect, Color::hex(0));
                let subtree = Subtree::single(document.reserve_id(), new);
                Op::Insert {
                    subtree,
                    parent,
                    index,
                }
            }
            2 => Op::Remove { node },
            3 => Op::Move {
                node,
                parent,
                index,
            },
            _ => {
                let position = Point::new(numbers.below(500) as f64, 0.0);
                let prop = Prop::Transform(Transform::at(position));
                Op::Set { node, prop }
            }
        }
    }

    #[test]
    fn many_random_changes_can_be_undone_and_redone() {
        let mut document = sample::cards(60);
        let start = document.clone();
        let mut history = History::default();
        let mut numbers = Numbers(1);
        let mut steps = 0;
        while steps < 200 {
            let op = random_op(&mut document, &mut numbers);
            // Some of them are impossible, for example moving a layer into itself.
            if history.commit(&mut document, vec![op]).is_ok() {
                steps += 1;
            }
        }
        let end = document.clone();
        while history.can_undo() {
            history.undo(&mut document);
        }
        assert_eq!(document.nodes, start.nodes);
        assert_eq!(document.pages(), start.pages());
        while history.can_redo() {
            history.redo(&mut document);
        }
        assert_eq!(document, end);
    }

    #[test]
    fn a_failing_step_changes_nothing() {
        let mut document = sample::cards(10);
        let before = document.clone();
        let mut history = History::default();
        let node = document.pages()[0].children[0];
        let ops = vec![Op::Remove { node }, Op::Remove { node }];
        assert!(history.commit(&mut document, ops).is_err());
        assert_eq!(document, before);
        assert!(!history.can_undo());
    }

    #[test]
    fn joined_steps_are_undone_together_and_rewound_ones_never_happened() {
        let mut document = sample::cards(60);
        let mut history = History::default();
        let mut numbers = Numbers(7);
        let mut change = |document: &mut Document, history: &mut History, count: usize| {
            let end = history.position() + count as u64;
            while history.position() < end {
                let op = random_op(document, &mut numbers);
                let _ = history.commit(document, vec![op]);
            }
        };
        change(&mut document, &mut history, 5);
        history.undo(&mut document);
        let start = document.clone();
        let mark = history.mark();
        change(&mut document, &mut history, 20);
        history.rewind(&mut document, &mark);
        assert_eq!(document.nodes, start.nodes);
        assert_eq!(document.pages(), start.pages());
        assert_eq!(history.position(), mark.position);
        assert!(history.can_redo(), "a rewind brings redo back");

        change(&mut document, &mut history, 20);
        let (end, position) = (document.clone(), history.position());
        history.join_since(&mark);
        assert_eq!(history.position(), position);
        assert_eq!(history.undos_to(position), Some(1));
        history.undo(&mut document);
        assert_eq!(document.nodes, start.nodes);
        assert_eq!(document.pages(), start.pages());
        history.redo(&mut document);
        assert_eq!(document, end);
        // Nothing since the mark is nothing to join.
        let mark = history.mark();
        history.join_since(&mark);
        assert_eq!(history.position(), position);
    }

    #[test]
    fn a_new_change_clears_redo() {
        let mut document = sample::cards(10);
        let mut history = History::default();
        let children = document.pages()[0].children.clone();
        let remove = |index: usize| {
            vec![Op::Remove {
                node: children[index],
            }]
        };
        history.commit(&mut document, remove(0)).unwrap();
        history.undo(&mut document);
        assert!(history.can_redo());
        history.commit(&mut document, vec![]).unwrap();
        assert!(history.can_redo(), "doing nothing keeps redo");
        history.commit(&mut document, remove(1)).unwrap();
        assert!(!history.can_redo());
    }
}
