use ropey::Rope;

/// A text file being edited, together with its cursor.
pub struct Buffer {
    rope: Rope,
    /// Position in chars from the start of the text.
    cursor: usize,
    /// Column that up/down try to return to after passing shorter lines.
    wanted_col: Option<usize>,
    modified: bool,
}

impl Buffer {
    pub fn from_text(text: &str) -> Self {
        Buffer {
            rope: Rope::from_str(text),
            cursor: 0,
            wanted_col: None,
            modified: false,
        }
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
        let line = self.rope.char_to_line(self.cursor);
        (line, self.cursor - self.rope.line_to_char(line))
    }

    pub fn is_modified(&self) -> bool {
        self.modified
    }

    pub fn insert_char(&mut self, c: char) {
        self.insert(c.encode_utf8(&mut [0; 4]));
    }

    /// Inserts pasted text, converted to this file's line endings.
    pub fn insert_text(&mut self, text: &str) {
        let text = text.replace("\r\n", "\n").replace('\r', "\n");
        self.insert(&text.replace('\n', self.line_ending()));
    }

    pub fn insert_newline(&mut self) {
        self.insert(self.line_ending());
    }

    pub fn backspace(&mut self) {
        let end = self.cursor;
        self.move_left();
        self.remove(self.cursor, end);
    }

    pub fn delete(&mut self) {
        let start = self.cursor;
        self.move_right();
        let end = self.cursor;
        self.cursor = start;
        self.remove(start, end);
    }

    pub fn move_left(&mut self) {
        let (line, col) = self.cursor();
        if col > 0 {
            self.cursor -= 1;
        } else if line > 0 {
            // Jumps over the whole line ending, which may be two chars.
            self.cursor = self.line_end(line - 1);
        }
        self.wanted_col = None;
    }

    pub fn move_right(&mut self) {
        let (line, _) = self.cursor();
        if self.cursor < self.line_end(line) {
            self.cursor += 1;
        } else if line + 1 < self.line_count() {
            self.cursor = self.rope.line_to_char(line + 1);
        }
        self.wanted_col = None;
    }

    pub fn move_up(&mut self) {
        let (line, _) = self.cursor();
        if line > 0 {
            self.move_to_line(line - 1);
        }
    }

    pub fn move_down(&mut self) {
        let (line, _) = self.cursor();
        if line + 1 < self.line_count() {
            self.move_to_line(line + 1);
        }
    }

    pub fn move_home(&mut self) {
        let (line, _) = self.cursor();
        self.cursor = self.rope.line_to_char(line);
        self.wanted_col = None;
    }

    pub fn move_end(&mut self) {
        let (line, _) = self.cursor();
        self.cursor = self.line_end(line);
        self.wanted_col = None;
    }

    fn move_to_line(&mut self, line: usize) {
        let col = *self.wanted_col.get_or_insert(self.cursor().1);
        let start = self.rope.line_to_char(line);
        self.cursor = (start + col).min(self.line_end(line));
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
    fn line_ending(&self) -> &'static str {
        let end = self.line_end(0);
        if self.rope.get_char(end) == Some('\r') {
            "\r\n"
        } else {
            "\n"
        }
    }

    fn insert(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        self.rope.insert(self.cursor, text);
        self.cursor += text.chars().count();
        self.wanted_col = None;
        self.modified = true;
    }

    fn remove(&mut self, start: usize, end: usize) {
        if start < end {
            self.rope.remove(start..end);
            self.modified = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
