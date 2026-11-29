//! Undo and redo.

/// How a change was made. Neighbouring changes of the same kind can be undone
/// together, except for `Other`, which always stands alone.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Kind {
    Typing,
    Backspace,
    Delete,
    Other,
}

/// One undo step: at char `at`, `removed` was replaced by `inserted`.
pub(crate) struct Step {
    pub at: usize,
    pub removed: String,
    pub inserted: String,
    pub cursor_before: usize,
    pub cursor_after: usize,
    pub kind: Kind,
}

#[derive(Default)]
pub(crate) struct History {
    /// Each step with the id of the text it leads to.
    done: Vec<(u64, Step)>,
    undone: Vec<(u64, Step)>,
    /// Whether the next change may still join the last step.
    open: bool,
    last_id: u64,
}

impl History {
    /// Identifies the current text, so a buffer can tell whether it is back at
    /// what was saved. The unchanged text is 0.
    pub fn current_id(&self) -> u64 {
        self.done.last().map_or(0, |(id, _)| *id)
    }

    /// Makes the next change start a step of its own.
    pub fn close_step(&mut self) {
        self.open = false;
    }

    pub fn record(&mut self, step: Step) {
        self.undone.clear();
        self.last_id += 1;
        match self.done.last_mut() {
            // `join` changes `last`, so it can't go in a pattern guard.
            Some((id, last)) if self.open => {
                if join(last, &step) {
                    *id = self.last_id;
                } else {
                    self.done.push((self.last_id, step));
                }
            }
            _ => self.done.push((self.last_id, step)),
        }
        self.open = true;
    }

    /// The step to take back, if any.
    pub fn undo(&mut self) -> Option<&Step> {
        let entry = self.done.pop()?;
        self.open = false;
        self.undone.push(entry);
        self.undone.last().map(|(_, step)| step)
    }

    /// The step to apply again, if any.
    pub fn redo(&mut self) -> Option<&Step> {
        let entry = self.undone.pop()?;
        self.open = false;
        self.done.push(entry);
        self.done.last().map(|(_, step)| step)
    }
}

/// Adds `next` to `last` if both belong to the same run of editing.
fn join(last: &mut Step, next: &Step) -> bool {
    if last.kind != next.kind {
        return false;
    }
    match next.kind {
        Kind::Typing => {
            let follows = next.at == last.at + last.inserted.chars().count();
            // A new word starts a new step.
            let new_word = last.inserted.ends_with(char::is_whitespace)
                && !next.inserted.starts_with(char::is_whitespace);
            if !follows || new_word || !next.removed.is_empty() {
                return false;
            }
            last.inserted.push_str(&next.inserted);
        }
        Kind::Backspace => {
            if next.at + next.removed.chars().count() != last.at {
                return false;
            }
            last.removed.insert_str(0, &next.removed);
            last.at = next.at;
        }
        Kind::Delete => {
            if next.at != last.at {
                return false;
            }
            last.removed.push_str(&next.removed);
        }
        Kind::Other => return false,
    }
    last.cursor_after = next.cursor_after;
    true
}
