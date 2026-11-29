use std::fs;
use std::io::{ErrorKind, Write};
use std::ops::Range;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use anyhow::{Context, bail};
use ropey::Rope;

use crate::history::{History, Kind, Step};

/// A text file being edited, together with its cursor.
pub struct Buffer {
    rope: Rope,
    path: Option<PathBuf>,
    /// Position in chars from the start of the text.
    cursor: usize,
    /// Where the selection started. It runs from here to the cursor.
    anchor: Option<usize>,
    /// Column that up/down try to return to after passing shorter lines.
    wanted_col: Option<usize>,
    history: History,
    /// The history's id for the text as it is on disk.
    saved_id: u64,
}

impl Buffer {
    pub fn from_text(text: &str) -> Self {
        Buffer {
            rope: Rope::from_str(text),
            path: None,
            cursor: 0,
            anchor: None,
            wanted_col: None,
            history: History::default(),
            saved_id: 0,
        }
    }

    /// Opens `path`. A file that does not exist yet starts out empty and is
    /// only created on the first save.
    pub fn open(path: &Path) -> anyhow::Result<Self> {
        let text = match fs::read_to_string(path) {
            Ok(text) => text,
            Err(e) if e.kind() == ErrorKind::NotFound => String::new(),
            Err(e) => {
                return Err(e).with_context(|| format!("cannot open {}", path.display()));
            }
        };
        let mut buffer = Self::from_text(&text);
        buffer.path = Some(path.to_path_buf());
        Ok(buffer)
    }

    /// Writes to a temporary file first and renames it over the target, so a
    /// failed save never leaves a half-written file behind.
    pub fn save(&mut self) -> anyhow::Result<()> {
        let path = self.path.as_deref().context("buffer has no file name")?;
        // Follow symlinks so the link survives and its target gets written.
        let target = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        let existing = fs::metadata(&target).ok().map(|m| m.permissions());
        if existing.as_ref().is_some_and(|p| p.readonly()) {
            bail!("file is read-only");
        }
        let dir = match target.parent() {
            Some(dir) if !dir.as_os_str().is_empty() => dir,
            _ => Path::new("."),
        };

        let mut temp = tempfile::Builder::new()
            // Narrowed by the umask, like any newly created file.
            .permissions(fs::Permissions::from_mode(0o666))
            .tempfile_in(dir)?;
        self.rope.write_to(&mut temp)?;
        temp.flush()?;
        if let Some(permissions) = existing {
            temp.as_file().set_permissions(permissions)?;
        }
        temp.as_file().sync_all()?;
        temp.persist(&target)?;

        self.history.close_step();
        self.saved_id = self.history.current_id();
        Ok(())
    }

    pub fn path(&self) -> Option<&PathBuf> {
        self.path.as_ref()
    }

    pub fn text(&self) -> String {
        self.rope.to_string()
    }

    /// The line at `index` without its line ending.
    pub fn line(&self, index: usize) -> String {
        let start = self.rope.line_to_char(index);
        self.rope.slice(start..self.line_end(index)).to_string()
    }

    pub fn line_count(&self) -> usize {
        self.rope.len_lines()
    }

    /// Zero-based (line, column), the column counted in chars.
    pub fn cursor(&self) -> (usize, usize) {
        self.line_col(self.cursor)
    }

    pub fn is_modified(&self) -> bool {
        self.history.current_id() != self.saved_id
    }

    /// The selected text as (line, column) of its start and end.
    pub fn selection(&self) -> Option<((usize, usize), (usize, usize))> {
        let range = self.selected_range()?;
        Some((self.line_col(range.start), self.line_col(range.end)))
    }

    pub fn selected_text(&self) -> Option<String> {
        self.selected_range()
            .map(|range| self.rope.slice(range).to_string())
    }

    /// Runs cursor movements while keeping the text they pass over selected.
    pub fn extend_selection(&mut self, motion: impl FnOnce(&mut Self)) {
        let anchor = self.anchor.take().unwrap_or(self.cursor);
        motion(self);
        self.anchor = Some(anchor);
    }

    pub fn select_all(&mut self) {
        self.jump_to(self.rope.len_chars());
        self.anchor = Some(0);
    }

    pub fn insert_char(&mut self, c: char) {
        self.insert(c.encode_utf8(&mut [0; 4]), Kind::Typing);
    }

    /// Inserts pasted text, converted to this file's line endings.
    pub fn insert_text(&mut self, text: &str) {
        let text = text.replace("\r\n", "\n").replace('\r', "\n");
        self.insert(&text.replace('\n', self.line_ending()), Kind::Other);
    }

    pub fn insert_newline(&mut self) {
        self.insert(self.line_ending(), Kind::Other);
    }

    pub fn backspace(&mut self) {
        if !self.delete_selection() {
            let start = self.position_left();
            self.replace(start, self.cursor, "", Kind::Backspace);
        }
    }

    pub fn delete(&mut self) {
        if !self.delete_selection() {
            let end = self.position_right();
            self.replace(self.cursor, end, "", Kind::Delete);
        }
    }

    /// What copying takes: the selection, or else the whole current line.
    pub fn copy_text(&self) -> String {
        if let Some(selected) = self.selected_text() {
            return selected;
        }
        if self.rope.len_chars() == 0 {
            return String::new();
        }
        let (line, _) = self.cursor();
        self.line(line) + self.line_ending()
    }

    /// Removes and returns what [`copy_text`](Self::copy_text) would take.
    pub fn cut(&mut self) -> String {
        let text = self.copy_text();
        if !self.delete_selection() {
            let line = self.cursor().0;
            let (start, end) = if line + 1 < self.line_count() {
                (
                    self.rope.line_to_char(line),
                    self.rope.line_to_char(line + 1),
                )
            } else if line > 0 {
                // The last line takes the line ending before it along.
                (self.line_end(line - 1), self.rope.len_chars())
            } else {
                (0, self.rope.len_chars())
            };
            self.replace(start, end, "", Kind::Other);
        }
        text
    }

    pub fn undo(&mut self) {
        if let Some(step) = self.history.undo() {
            let end = step.at + step.inserted.chars().count();
            self.rope.remove(step.at..end);
            self.rope.insert(step.at, &step.removed);
            self.cursor = step.cursor_before;
            self.anchor = None;
            self.wanted_col = None;
        }
    }

    pub fn redo(&mut self) {
        if let Some(step) = self.history.redo() {
            let end = step.at + step.removed.chars().count();
            self.rope.remove(step.at..end);
            self.rope.insert(step.at, &step.inserted);
            self.cursor = step.cursor_after;
            self.anchor = None;
            self.wanted_col = None;
        }
    }

    /// With a selection, left and right go to its start or end.
    pub fn move_left(&mut self) {
        let target = match self.selected_range() {
            Some(range) => range.start,
            None => self.position_left(),
        };
        self.jump_to(target);
    }

    pub fn move_right(&mut self) {
        let target = match self.selected_range() {
            Some(range) => range.end,
            None => self.position_right(),
        };
        self.jump_to(target);
    }

    pub fn move_up(&mut self) {
        self.anchor = None;
        let (line, _) = self.cursor();
        if line > 0 {
            self.move_to_line(line - 1);
        }
    }

    pub fn move_down(&mut self) {
        self.anchor = None;
        let (line, _) = self.cursor();
        if line + 1 < self.line_count() {
            self.move_to_line(line + 1);
        }
    }

    pub fn move_home(&mut self) {
        let (line, _) = self.cursor();
        self.jump_to(self.rope.line_to_char(line));
    }

    pub fn move_end(&mut self) {
        let (line, _) = self.cursor();
        self.jump_to(self.line_end(line));
    }

    /// A cursor movement other than up or down.
    fn jump_to(&mut self, position: usize) {
        self.cursor = position;
        self.anchor = None;
        self.wanted_col = None;
        self.history.close_step();
    }

    fn position_left(&self) -> usize {
        let (line, col) = self.cursor();
        if col > 0 {
            self.cursor - 1
        } else if line > 0 {
            // Jumps over the whole line ending, which may be two chars.
            self.line_end(line - 1)
        } else {
            self.cursor
        }
    }

    fn position_right(&self) -> usize {
        let (line, _) = self.cursor();
        if self.cursor < self.line_end(line) {
            self.cursor + 1
        } else if line + 1 < self.line_count() {
            self.rope.line_to_char(line + 1)
        } else {
            self.cursor
        }
    }

    fn move_to_line(&mut self, line: usize) {
        let col = *self.wanted_col.get_or_insert(self.cursor().1);
        let start = self.rope.line_to_char(line);
        self.cursor = (start + col).min(self.line_end(line));
        self.history.close_step();
    }

    /// Position just before the line ending of `line`.
    fn line_end(&self, line: usize) -> usize {
        let slice = self.rope.line(line);
        let mut len = slice.len_chars();
        // These are the characters ropey treats as line breaks.
        while len > 0
            && matches!(
                slice.char(len - 1),
                '\n' | '\r' | '\u{b}' | '\u{c}' | '\u{85}' | '\u{2028}' | '\u{2029}'
            )
        {
            len -= 1;
        }
        self.rope.line_to_char(line) + len
    }

    /// The ending used by the first line, `\n` if there is none yet.
    pub fn line_ending(&self) -> &'static str {
        let end = self.line_end(0);
        if self.rope.get_char(end) == Some('\r') {
            "\r\n"
        } else {
            "\n"
        }
    }

    /// Inserts at the cursor, or in place of the selection.
    fn insert(&mut self, text: &str, kind: Kind) {
        let range = self.selected_range().unwrap_or(self.cursor..self.cursor);
        self.replace(range.start, range.end, text, kind);
    }

    /// Returns false if nothing is selected.
    fn delete_selection(&mut self) -> bool {
        let range = self.selected_range();
        if let Some(range) = &range {
            self.replace(range.start, range.end, "", Kind::Other);
        }
        range.is_some()
    }

    fn selected_range(&self) -> Option<Range<usize>> {
        let anchor = self.anchor?;
        (anchor != self.cursor).then(|| anchor.min(self.cursor)..anchor.max(self.cursor))
    }

    fn line_col(&self, position: usize) -> (usize, usize) {
        let line = self.rope.char_to_line(position);
        (line, position - self.rope.line_to_char(line))
    }

    /// The only way the text changes, apart from undo and redo. Leaves the
    /// cursor after the new text.
    fn replace(&mut self, start: usize, end: usize, text: &str, kind: Kind) {
        if start == end && text.is_empty() {
            return;
        }
        let removed = self.rope.slice(start..end).to_string();
        self.rope.remove(start..end);
        self.rope.insert(start, text);
        let cursor_before = self.cursor;
        self.cursor = start + text.chars().count();
        self.anchor = None;
        self.wanted_col = None;
        self.history.record(Step {
            at: start,
            removed,
            inserted: text.to_string(),
            cursor_before,
            cursor_after: self.cursor,
            kind,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::os::unix::fs::PermissionsExt;

    fn at(text: &str, line: usize, col: usize) -> Buffer {
        let mut b = Buffer::from_text(text);
        for _ in 0..line {
            b.move_down();
        }
        b.move_home();
        for _ in 0..col {
            b.move_right();
        }
        b
    }

    #[test]
    fn typing_inserts_at_cursor_and_marks_modified() {
        let mut b = at("ac", 0, 1);
        assert!(!b.is_modified());
        b.insert_char('b');
        assert_eq!(b.text(), "abc");
        assert_eq!(b.cursor(), (0, 2));
        assert!(b.is_modified());
    }

    #[test]
    fn newline_splits_the_line() {
        let mut b = at("ab", 0, 1);
        b.insert_newline();
        assert_eq!(b.text(), "a\nb");
        assert_eq!(b.cursor(), (1, 0));
    }

    #[test]
    fn newline_keeps_windows_line_endings() {
        let mut b = at("ab\r\ncd", 0, 1);
        b.insert_newline();
        assert_eq!(b.text(), "a\r\nb\r\ncd");
    }

    #[test]
    fn backspace_joins_lines_and_removes_whole_crlf() {
        let mut b = at("ab\r\ncd", 1, 0);
        b.backspace();
        assert_eq!(b.text(), "abcd");
        assert_eq!(b.cursor(), (0, 2));
    }

    #[test]
    fn delete_removes_under_cursor_and_whole_crlf() {
        let mut b = at("ab\r\ncd", 0, 1);
        b.delete();
        assert_eq!(b.text(), "a\r\ncd");
        b.delete();
        assert_eq!(b.text(), "acd");
    }

    #[test]
    fn backspace_at_start_and_delete_at_end_change_nothing() {
        let mut b = at("a", 0, 0);
        b.backspace();
        b.move_end();
        b.delete();
        assert_eq!(b.text(), "a");
        assert!(!b.is_modified());
    }

    #[test]
    fn left_and_right_wrap_across_lines() {
        let mut b = at("ab\r\ncd", 0, 2);
        b.move_right();
        assert_eq!(b.cursor(), (1, 0));
        b.move_left();
        assert_eq!(b.cursor(), (0, 2));
    }

    #[test]
    fn up_and_down_remember_the_wanted_column() {
        let mut b = at("hello\nhi\nworld", 0, 4);
        b.move_down();
        assert_eq!(b.cursor(), (1, 2));
        b.move_down();
        assert_eq!(b.cursor(), (2, 4));
        b.move_down();
        assert_eq!(b.cursor(), (2, 4));
    }

    #[test]
    fn trailing_newline_gives_an_empty_last_line() {
        let b = Buffer::from_text("a\n");
        assert_eq!(b.line_count(), 2);
        assert_eq!(b.line(0), "a");
        assert_eq!(b.line(1), "");
    }

    #[test]
    fn paste_normalizes_line_endings() {
        let mut b = Buffer::from_text("");
        b.insert_text("a\rb\r\nc");
        assert_eq!(b.text(), "a\nb\nc");
        assert_eq!(b.cursor(), (2, 1));
    }

    fn type_str(b: &mut Buffer, text: &str) {
        text.chars().for_each(|c| b.insert_char(c));
    }

    #[test]
    fn undo_removes_typing_a_word_at_a_time() {
        let mut b = Buffer::from_text("");
        type_str(&mut b, "one two");
        b.undo();
        assert_eq!(b.text(), "one ");
        assert_eq!(b.cursor(), (0, 4));
        b.undo();
        assert_eq!(b.text(), "");
    }

    #[test]
    fn redo_restores_text_and_cursor() {
        let mut b = Buffer::from_text("");
        type_str(&mut b, "hi");
        b.undo();
        b.redo();
        assert_eq!(b.text(), "hi");
        assert_eq!(b.cursor(), (0, 2));
    }

    #[test]
    fn moving_the_cursor_starts_a_new_undo_step() {
        let mut b = Buffer::from_text("");
        type_str(&mut b, "ab");
        b.move_left();
        b.insert_char('x');
        b.undo();
        assert_eq!(b.text(), "ab");
        assert_eq!(b.cursor(), (0, 1));
    }

    #[test]
    fn a_run_of_backspaces_or_deletes_is_one_step() {
        let mut b = at("abcdef", 0, 3);
        b.backspace();
        b.backspace();
        b.undo();
        assert_eq!(b.text(), "abcdef");
        assert_eq!(b.cursor(), (0, 3));
        b.delete();
        b.delete();
        b.undo();
        assert_eq!(b.text(), "abcdef");
        assert_eq!(b.cursor(), (0, 3));
    }

    #[test]
    fn newlines_and_pastes_are_their_own_steps() {
        let mut b = Buffer::from_text("");
        b.insert_char('a');
        b.insert_newline();
        b.insert_text("pasted");
        b.insert_char('z');
        b.undo();
        assert_eq!(b.text(), "a\npasted");
        b.undo();
        assert_eq!(b.text(), "a\n");
        b.undo();
        assert_eq!(b.text(), "a");
    }

    #[test]
    fn a_new_edit_discards_the_redo_history() {
        let mut b = Buffer::from_text("");
        b.insert_char('a');
        b.undo();
        b.insert_char('b');
        b.redo();
        assert_eq!(b.text(), "b");
    }

    #[test]
    fn undo_and_redo_on_empty_history_do_nothing() {
        let mut b = Buffer::from_text("x");
        b.undo();
        b.redo();
        assert_eq!(b.text(), "x");
        assert!(!b.is_modified());
    }

    #[test]
    fn modified_follows_the_saved_state_through_undo_and_redo() {
        let dir = tempfile::tempdir().unwrap();
        let mut b = Buffer::open(&dir.path().join("f")).unwrap();
        type_str(&mut b, "ab");
        b.save().unwrap();
        b.insert_char('c');
        // Saving ends the step, so this only takes back what came after.
        b.undo();
        assert_eq!(b.text(), "ab");
        assert!(!b.is_modified());
        b.undo();
        assert!(b.is_modified());
        b.redo();
        assert!(!b.is_modified());
        b.undo();
        b.insert_char('q');
        assert!(b.is_modified());
    }

    #[test]
    fn extending_a_movement_selects_text_in_either_direction() {
        let mut b = at("hello\nworld", 0, 2);
        b.extend_selection(Buffer::move_down);
        assert_eq!(b.selected_text().as_deref(), Some("llo\nwo"));
        assert_eq!(b.selection(), Some(((0, 2), (1, 2))));
        let mut b = at("abc", 0, 2);
        b.extend_selection(Buffer::move_left);
        b.extend_selection(Buffer::move_left);
        assert_eq!(b.selected_text().as_deref(), Some("ab"));
        assert_eq!(b.cursor(), (0, 0));
    }

    #[test]
    fn going_back_to_the_start_leaves_no_selection() {
        let mut b = at("abc", 0, 1);
        b.extend_selection(Buffer::move_right);
        b.extend_selection(Buffer::move_left);
        assert_eq!(b.selection(), None);
        assert_eq!(b.selected_text(), None);
    }

    #[test]
    fn plain_left_and_right_collapse_to_the_ends_of_the_selection() {
        for (motion, expected) in [
            (Buffer::move_left as fn(&mut Buffer), 1),
            (Buffer::move_right, 3),
        ] {
            let mut b = at("abcde", 0, 1);
            b.extend_selection(Buffer::move_right);
            b.extend_selection(Buffer::move_right);
            motion(&mut b);
            assert_eq!(b.cursor(), (0, expected));
            assert_eq!(b.selection(), None);
        }
    }

    #[test]
    fn other_plain_movements_drop_the_selection() {
        for motion in [
            Buffer::move_up,
            Buffer::move_down,
            Buffer::move_home,
            Buffer::move_end,
        ] {
            let mut b = at("ab\ncd", 0, 1);
            b.extend_selection(Buffer::move_right);
            motion(&mut b);
            assert_eq!(b.selection(), None);
        }
    }

    #[test]
    fn typing_replaces_the_selection_and_undo_brings_it_back() {
        let mut b = at("one two", 0, 0);
        for _ in 0..3 {
            b.extend_selection(Buffer::move_right);
        }
        type_str(&mut b, "six");
        assert_eq!(b.text(), "six two");
        assert_eq!(b.selection(), None);
        b.undo();
        assert_eq!(b.text(), "one two");
    }

    #[test]
    fn backspace_delete_newline_and_paste_replace_the_selection() {
        type Case = (fn(&mut Buffer), &'static str);
        let edits: [Case; 4] = [
            (Buffer::backspace, "ad"),
            (Buffer::delete, "ad"),
            (Buffer::insert_newline, "a\nd"),
            (|b| b.insert_text("XY"), "aXYd"),
        ];
        for (apply, expected) in edits {
            let mut b = at("abcd", 0, 1);
            b.extend_selection(Buffer::move_right);
            b.extend_selection(Buffer::move_right);
            apply(&mut b);
            assert_eq!(b.text(), expected);
        }
    }

    #[test]
    fn select_all_covers_the_whole_text() {
        let mut b = at("ab\ncd", 0, 1);
        b.select_all();
        assert_eq!(b.selected_text().as_deref(), Some("ab\ncd"));
    }

    #[test]
    fn undo_clears_the_selection() {
        let mut b = Buffer::from_text("");
        type_str(&mut b, "abc");
        b.select_all();
        b.undo();
        assert_eq!(b.selection(), None);
    }

    #[test]
    fn copy_takes_the_selection_or_else_the_whole_line() {
        let mut b = at("abc\r\ndef", 0, 1);
        assert_eq!(b.copy_text(), "abc\r\n");
        b.extend_selection(Buffer::move_right);
        assert_eq!(b.copy_text(), "b");
        assert_eq!(at("abc\ndef", 1, 1).copy_text(), "def\n");
        assert_eq!(Buffer::from_text("").copy_text(), "");
    }

    #[test]
    fn cut_removes_the_selection_as_one_undo_step() {
        let mut b = at("abcd", 0, 1);
        b.extend_selection(Buffer::move_right);
        b.extend_selection(Buffer::move_right);
        assert_eq!(b.cut(), "bc");
        assert_eq!(b.text(), "ad");
        b.undo();
        assert_eq!(b.text(), "abcd");
    }

    #[test]
    fn cut_without_a_selection_removes_the_line() {
        let mut b = at("one\ntwo\nthree", 1, 2);
        assert_eq!(b.cut(), "two\n");
        assert_eq!(b.text(), "one\nthree");
        assert_eq!(b.cursor(), (1, 0));
    }

    #[test]
    fn cutting_the_last_line_leaves_no_empty_line_behind() {
        let mut b = at("one\ntwo", 1, 1);
        assert_eq!(b.cut(), "two\n");
        assert_eq!(b.text(), "one");
        assert_eq!(b.cut(), "one\n");
        assert_eq!(b.text(), "");
        assert_eq!(b.cut(), "");
    }

    #[test]
    fn opening_a_missing_file_gives_an_empty_buffer_and_creates_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("new.txt");
        let b = Buffer::open(&path).unwrap();
        assert_eq!(b.text(), "");
        assert!(!path.exists());
    }

    #[test]
    fn open_edit_save_writes_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.txt");
        fs::write(&path, "world").unwrap();
        let mut b = Buffer::open(&path).unwrap();
        b.insert_text("hello ");
        b.save().unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "hello world");
        assert!(!b.is_modified());
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn saving_keeps_permissions() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("run.sh");
        fs::write(&path, "x").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        let mut b = Buffer::open(&path).unwrap();
        b.insert_char('y');
        b.save().unwrap();
        let mode = fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o755);
    }

    #[test]
    fn new_files_get_the_same_permissions_as_any_other_new_file() {
        let dir = tempfile::tempdir().unwrap();
        let normal = dir.path().join("normal");
        fs::write(&normal, "").unwrap();
        let path = dir.path().join("new.txt");
        Buffer::open(&path).unwrap().save().unwrap();
        let mode = |p: &Path| fs::metadata(p).unwrap().permissions().mode();
        assert_eq!(mode(&path), mode(&normal));
    }

    #[test]
    fn saving_through_a_symlink_keeps_the_link() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("target.txt");
        let link = dir.path().join("link.txt");
        fs::write(&target, "x").unwrap();
        std::os::unix::fs::symlink(&target, &link).unwrap();
        let mut b = Buffer::open(&link).unwrap();
        b.insert_char('y');
        b.save().unwrap();
        assert!(fs::symlink_metadata(&link).unwrap().is_symlink());
        assert_eq!(fs::read_to_string(&target).unwrap(), "yx");
    }

    #[test]
    fn read_only_files_are_not_overwritten() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ro.txt");
        fs::write(&path, "x").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o444)).unwrap();
        let mut b = Buffer::open(&path).unwrap();
        b.insert_char('y');
        assert!(b.save().is_err());
        assert!(b.is_modified());
        assert_eq!(fs::read_to_string(&path).unwrap(), "x");
    }

    #[test]
    fn non_utf8_files_and_directories_are_refused() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("bin");
        fs::write(&path, [0xff, 0xfe, 0x00]).unwrap();
        assert!(Buffer::open(&path).is_err());
        assert!(Buffer::open(dir.path()).is_err());
    }
}
