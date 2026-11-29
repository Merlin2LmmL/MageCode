use magecode_core::Buffer;
use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::layout::Rect;
use ratatui::style::Style;

use crate::clipboard::{Clipboard, SystemClipboard};
use crate::view;

const HELP: &str = "Ctrl+S Save  Ctrl+Q Quit  Ctrl+Z/Y Undo/Redo  Ctrl+C/X/V Copy/Cut/Paste";
/// Status bar and message line.
const BOTTOM_ROWS: u16 = 2;

pub struct App {
    pub buffer: Buffer,
    pub clipboard: Box<dyn Clipboard>,
    pub should_quit: bool,
    /// Replaces the key help until the next key press.
    message: Option<String>,
    /// Set after Ctrl+Q on unsaved changes; a second Ctrl+Q then quits.
    quit_armed: bool,
    /// First visible line and first visible screen column.
    scroll_line: usize,
    scroll_col: usize,
    /// Height of the text area at the last draw, used for paging.
    page_height: usize,
}

impl App {
    pub fn new(buffer: Buffer) -> Self {
        App {
            buffer,
            clipboard: Box::new(SystemClipboard::offline()),
            should_quit: false,
            message: None,
            quit_armed: false,
            scroll_line: 0,
            scroll_col: 0,
            page_height: 1,
        }
    }

    pub fn handle_key(&mut self, key: KeyEvent) {
        let quit_armed = std::mem::take(&mut self.quit_armed);
        self.message = None;

        if key.modifiers.contains(KeyModifiers::CONTROL) {
            match key.code {
                KeyCode::Char('s') => self.save(),
                KeyCode::Char('z') => self.buffer.undo(),
                KeyCode::Char('y') => self.buffer.redo(),
                KeyCode::Char('a') => self.buffer.select_all(),
                KeyCode::Char('c') => {
                    let text = self.buffer.copy_text();
                    self.copy(&text);
                }
                KeyCode::Char('x') => {
                    let text = self.buffer.cut();
                    self.copy(&text);
                }
                KeyCode::Char('v') => {
                    if let Some(text) = self.clipboard.get() {
                        self.buffer.insert_text(&text);
                    }
                }
                KeyCode::Char('q') => self.quit(quit_armed),
                _ => {}
            }
            return;
        }
        if key.modifiers.contains(KeyModifiers::ALT) {
            return;
        }

        if let Some(motion) = motion(key.code, self.page_height) {
            if key.modifiers.contains(KeyModifiers::SHIFT) {
                self.buffer.extend_selection(motion);
            } else {
                motion(&mut self.buffer);
            }
            return;
        }

        let buffer = &mut self.buffer;
        match key.code {
            KeyCode::Char(c) => buffer.insert_char(c),
            KeyCode::Tab => buffer.insert_char('\t'),
            KeyCode::Enter => buffer.insert_newline(),
            KeyCode::Backspace => buffer.backspace(),
            KeyCode::Delete => buffer.delete(),
            _ => {}
        }
    }

    pub fn paste(&mut self, text: &str) {
        self.quit_armed = false;
        self.message = None;
        self.buffer.insert_text(text);
    }

    pub fn draw(&mut self, frame: &mut Frame) {
        let area = frame.area();
        let text_height = area.height.saturating_sub(BOTTOM_ROWS);
        let gutter = view::gutter_width(self.buffer.line_count(), area.width);
        let width = usize::from(area.width - gutter);
        self.page_height = usize::from(text_height).max(1);

        let (line, col) = self.buffer.cursor();
        let screen_col = view::screen_col(&self.buffer.line(line), col);
        self.scroll_line = view::scroll_to(self.scroll_line, line, self.page_height);
        self.scroll_col = view::scroll_to(self.scroll_col, screen_col, width.max(1));

        let screen = frame.buffer_mut();
        let visible = self.scroll_line..self.buffer.line_count();
        let selection = self.buffer.selection();
        for (y, index) in (0..text_height).zip(visible) {
            let text = self.buffer.line(index);
            let row = view::visible_part(&text, self.scroll_col, width);
            screen.set_string(gutter, y, row, Style::new());
            let selected =
                selection.and_then(|selection| view::selected_cols(&text, index, selection));
            if let Some(cols) = selected {
                // Both ends clipped to the part of the line that is on screen.
                let clip = |col: usize| col.saturating_sub(self.scroll_col).min(width) as u16;
                let (start, end) = (clip(cols.start), clip(cols.end));
                let cells = Rect::new(gutter + start, y, end - start, 1);
                screen.set_style(cells, Style::new().reversed());
            }
            if gutter > 0 {
                let digits = usize::from(gutter) - 1;
                let number = format!("{:>digits$}", index + 1);
                screen.set_string(0, y, number, Style::new().dim());
            }
        }

        if area.height >= BOTTOM_ROWS {
            let status = Rect::new(0, text_height, area.width, 1);
            screen.set_style(status, Style::new().reversed());
            screen.set_stringn(
                0,
                status.y,
                self.status_text(line, col),
                usize::from(area.width),
                Style::new().reversed(),
            );
            let message = self.message.as_deref().unwrap_or(HELP);
            screen.set_stringn(
                0,
                status.y + 1,
                message,
                usize::from(area.width),
                Style::new(),
            );
        }

        if text_height > 0 {
            // Both offsets are smaller than the area, so they fit in a u16.
            frame.set_cursor_position((
                gutter + (screen_col - self.scroll_col) as u16,
                (line - self.scroll_line) as u16,
            ));
        }
    }

    fn status_text(&self, line: usize, col: usize) -> String {
        let name = match self.buffer.path() {
            Some(path) => path.display().to_string(),
            None => "[no name]".to_string(),
        };
        let modified = if self.buffer.is_modified() {
            " [modified]"
        } else {
            ""
        };
        // A file name may contain control characters too.
        let name = view::visible_part(&name, 0, name.chars().count() * 4);
        format!(" {name}{modified}   {}:{}", line + 1, col + 1)
    }

    fn copy(&mut self, text: &str) {
        // Copying nothing shouldn't wipe what was copied before.
        if !text.is_empty() && !self.clipboard.set(text) {
            self.message = Some("Copied only inside MageCode: no system clipboard.".to_string());
        }
    }

    fn save(&mut self) {
        self.message = Some(match self.buffer.save() {
            Ok(()) => "Saved".to_string(),
            Err(error) => format!("Save failed: {error:#}"),
        });
    }

    fn quit(&mut self, confirmed: bool) {
        if confirmed || !self.buffer.is_modified() {
            self.should_quit = true;
        } else {
            self.quit_armed = true;
            self.message =
                Some("Unsaved changes. Press Ctrl+Q again to quit without saving.".to_string());
        }
    }
}

/// The cursor movement a key stands for, if it is one.
fn motion(code: KeyCode, page_height: usize) -> Option<impl Fn(&mut Buffer)> {
    let (step, times): (fn(&mut Buffer), usize) = match code {
        KeyCode::Left => (Buffer::move_left, 1),
        KeyCode::Right => (Buffer::move_right, 1),
        KeyCode::Up => (Buffer::move_up, 1),
        KeyCode::Down => (Buffer::move_down, 1),
        KeyCode::Home => (Buffer::move_home, 1),
        KeyCode::End => (Buffer::move_end, 1),
        KeyCode::PageUp => (Buffer::move_up, page_height),
        KeyCode::PageDown => (Buffer::move_down, page_height),
        _ => return None,
    };
    Some(move |buffer: &mut Buffer| (0..times).for_each(|_| step(buffer)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use ratatui::style::Modifier;
    use std::cell::RefCell;
    use std::rc::Rc;

    fn app(text: &str) -> App {
        App::new(Buffer::from_text(text))
    }

    fn press(app: &mut App, code: KeyCode) {
        app.handle_key(KeyEvent::new(code, KeyModifiers::NONE));
    }

    fn ctrl(app: &mut App, c: char) {
        app.handle_key(KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL));
    }

    /// Draws the app and returns the screen rows and the cursor position.
    fn screen(app: &mut App, width: u16, height: u16) -> (Vec<String>, (u16, u16)) {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal.draw(|frame| app.draw(frame)).unwrap();
        let buffer = terminal.backend().buffer().clone();
        let rows = (0..height)
            .map(|y| {
                let row: String = (0..width).map(|x| buffer[(x, y)].symbol()).collect();
                row.trim_end().to_string()
            })
            .collect();
        let cursor = terminal.get_cursor_position().unwrap();
        (rows, (cursor.x, cursor.y))
    }

    #[test]
    fn shows_content_and_places_the_cursor() {
        let mut app = app("one\ntwo");
        press(&mut app, KeyCode::Down);
        press(&mut app, KeyCode::Right);
        let (rows, cursor) = screen(&mut app, 60, 4);
        assert_eq!(rows[..2], ["  1 one", "  2 two"]);
        assert_eq!(cursor, (5, 1));
    }

    #[test]
    fn typing_keys_changes_the_text() {
        let mut app = app("");
        press(&mut app, KeyCode::Char('h'));
        app.handle_key(KeyEvent::new(KeyCode::Char('I'), KeyModifiers::SHIFT));
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Tab);
        press(&mut app, KeyCode::Char('x'));
        press(&mut app, KeyCode::Backspace);
        assert_eq!(app.buffer.text(), "hI\n\t");
    }

    #[test]
    fn unknown_ctrl_shortcuts_do_not_type_letters() {
        let mut app = app("");
        ctrl(&mut app, 'k');
        assert_eq!(app.buffer.text(), "");
    }

    #[test]
    fn tabs_and_wide_characters_keep_the_cursor_aligned() {
        let mut app = app("\t日x");
        press(&mut app, KeyCode::End);
        let (rows, cursor) = screen(&mut app, 60, 3);
        assert!(rows[0].starts_with("  1     日"));
        assert_eq!(cursor, (11, 0));
    }

    #[test]
    fn control_characters_never_reach_the_terminal() {
        let mut app = app("a\u{1b}[2Jb");
        let (rows, _) = screen(&mut app, 60, 3);
        assert_eq!(rows[0], "  1 a\u{fffd}[2Jb");
    }

    #[test]
    fn scrolls_to_keep_the_cursor_visible() {
        let mut app = app("0\n1\n2\n3\n4\n5");
        for _ in 0..5 {
            press(&mut app, KeyCode::Down);
        }
        let (rows, cursor) = screen(&mut app, 60, 4);
        assert_eq!(rows[..2], ["  5 4", "  6 5"]);
        assert_eq!(cursor, (4, 1));
        for _ in 0..5 {
            press(&mut app, KeyCode::Up);
        }
        let (rows, cursor) = screen(&mut app, 60, 4);
        assert_eq!(rows[..2], ["  1 0", "  2 1"]);
        assert_eq!(cursor, (4, 0));
    }

    #[test]
    fn scrolls_sideways_on_long_lines() {
        let mut app = app("abcdefghij");
        press(&mut app, KeyCode::End);
        let (rows, cursor) = screen(&mut app, 9, 3);
        assert_eq!(rows[0], "  1 ghij");
        assert_eq!(cursor, (8, 0));
    }

    #[test]
    fn page_down_moves_by_the_height_of_the_text_area() {
        let mut app = app("0\n1\n2\n3\n4\n5");
        screen(&mut app, 60, 5);
        press(&mut app, KeyCode::PageDown);
        assert_eq!(app.buffer.cursor().0, 3);
    }

    #[test]
    fn status_bar_shows_modified_marker_and_key_help() {
        let mut app = app("");
        press(&mut app, KeyCode::Char('a'));
        let (rows, _) = screen(&mut app, 60, 4);
        assert!(rows[2].contains("[no name] [modified]"));
        assert!(rows[2].contains("1:2"));
        assert!(rows[3].contains("Ctrl+S Save"));
        assert!(rows[3].contains("Ctrl+Q Quit"));
    }

    #[test]
    fn ctrl_q_quits_at_once_when_nothing_changed() {
        let mut app = app("x");
        ctrl(&mut app, 'q');
        assert!(app.should_quit);
    }

    #[test]
    fn ctrl_q_asks_twice_when_there_are_unsaved_changes() {
        let mut app = app("");
        press(&mut app, KeyCode::Char('a'));
        ctrl(&mut app, 'q');
        assert!(!app.should_quit);
        assert!(screen(&mut app, 80, 4).0[3].contains("Unsaved changes"));
        // Any other key cancels the pending quit.
        press(&mut app, KeyCode::Left);
        ctrl(&mut app, 'q');
        assert!(!app.should_quit);
        ctrl(&mut app, 'q');
        assert!(app.should_quit);
    }

    #[test]
    fn ctrl_s_saves_and_reports_it() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("f.txt");
        let mut app = App::new(Buffer::open(&path).unwrap());
        press(&mut app, KeyCode::Char('a'));
        ctrl(&mut app, 's');
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "a");
        assert!(screen(&mut app, 80, 4).0[3].contains("Saved"));
    }

    #[test]
    fn a_failed_save_is_shown_instead_of_crashing() {
        let mut app = app("");
        ctrl(&mut app, 's');
        assert!(screen(&mut app, 80, 4).0[3].contains("Save failed"));
    }

    #[test]
    fn ctrl_z_undoes_and_ctrl_y_redoes() {
        let mut app = app("");
        press(&mut app, KeyCode::Char('a'));
        ctrl(&mut app, 'z');
        assert_eq!(app.buffer.text(), "");
        ctrl(&mut app, 'y');
        assert_eq!(app.buffer.text(), "a");
    }

    fn shift(app: &mut App, code: KeyCode) {
        app.handle_key(KeyEvent::new(code, KeyModifiers::SHIFT));
    }

    #[test]
    fn shift_with_movement_keys_selects() {
        let mut app = app("abc\ndef");
        shift(&mut app, KeyCode::Right);
        shift(&mut app, KeyCode::Down);
        assert_eq!(app.buffer.selected_text().as_deref(), Some("abc\nd"));
        press(&mut app, KeyCode::Home);
        assert_eq!(app.buffer.selected_text(), None);
        shift(&mut app, KeyCode::End);
        assert_eq!(app.buffer.selected_text().as_deref(), Some("def"));
    }

    #[test]
    fn ctrl_a_selects_everything() {
        let mut app = app("abc\ndef");
        ctrl(&mut app, 'a');
        press(&mut app, KeyCode::Char('z'));
        assert_eq!(app.buffer.text(), "z");
    }

    /// The screen cells drawn as selected, as (x, y).
    fn highlighted(app: &mut App, width: u16, height: u16) -> Vec<(u16, u16)> {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal.draw(|frame| app.draw(frame)).unwrap();
        let buffer = terminal.backend().buffer();
        // The status bar is reversed too, so only look at the text rows.
        (0..height - 2)
            .flat_map(|y| (0..width).map(move |x| (x, y)))
            .filter(|&at| buffer[at].modifier.contains(Modifier::REVERSED))
            .collect()
    }

    #[test]
    fn the_selection_is_highlighted_including_line_breaks() {
        let mut app = app("ab\ncd");
        press(&mut app, KeyCode::Right);
        shift(&mut app, KeyCode::Down);
        // "b", the line break after it, and "c".
        assert_eq!(highlighted(&mut app, 20, 4), [(5, 0), (6, 0), (4, 1)]);
    }

    #[test]
    fn the_highlight_follows_tabs_and_sideways_scrolling() {
        let mut tabbed = app("\tx");
        shift(&mut tabbed, KeyCode::Right);
        assert_eq!(
            highlighted(&mut tabbed, 20, 3),
            [(4, 0), (5, 0), (6, 0), (7, 0)]
        );
        let mut long = app("abcdefghij");
        shift(&mut long, KeyCode::End);
        // Columns 6 to 9 are visible after the gutter; the cursor follows them.
        assert_eq!(
            highlighted(&mut long, 9, 3),
            [(4, 0), (5, 0), (6, 0), (7, 0)]
        );
    }

    /// Stands in for the system clipboard, which tests must not overwrite.
    #[derive(Clone, Default)]
    struct SharedClipboard(Rc<RefCell<Option<String>>>);

    impl Clipboard for SharedClipboard {
        fn set(&mut self, text: &str) -> bool {
            *self.0.borrow_mut() = Some(text.to_string());
            true
        }

        fn get(&mut self) -> Option<String> {
            self.0.borrow().clone()
        }
    }

    fn app_with_clipboard(text: &str) -> (App, SharedClipboard) {
        let mut app = app(text);
        let clipboard = SharedClipboard::default();
        app.clipboard = Box::new(clipboard.clone());
        (app, clipboard)
    }

    #[test]
    fn ctrl_c_and_ctrl_x_put_text_on_the_clipboard() {
        let (mut app, mut clipboard) = app_with_clipboard("abc");
        shift(&mut app, KeyCode::Right);
        ctrl(&mut app, 'c');
        assert_eq!(clipboard.get().as_deref(), Some("a"));
        assert_eq!(app.buffer.text(), "abc");
        ctrl(&mut app, 'x');
        assert_eq!(app.buffer.text(), "bc");
    }

    #[test]
    fn ctrl_v_pastes_what_another_program_copied() {
        let (mut app, mut clipboard) = app_with_clipboard("");
        clipboard.set("from\r\noutside");
        ctrl(&mut app, 'v');
        assert_eq!(app.buffer.text(), "from\noutside");
    }

    #[test]
    fn copying_nothing_keeps_the_clipboard() {
        let (mut app, mut clipboard) = app_with_clipboard("");
        clipboard.set("keep");
        ctrl(&mut app, 'c');
        ctrl(&mut app, 'x');
        assert_eq!(clipboard.get().as_deref(), Some("keep"));
    }

    #[test]
    fn without_a_system_clipboard_copy_and_paste_work_inside_the_editor() {
        let mut app = app("ab");
        shift(&mut app, KeyCode::Right);
        ctrl(&mut app, 'c');
        assert!(screen(&mut app, 80, 4).0[3].contains("only inside MageCode"));
        press(&mut app, KeyCode::End);
        ctrl(&mut app, 'v');
        assert_eq!(app.buffer.text(), "aba");
    }

    #[test]
    fn the_gutter_grows_with_the_number_of_lines() {
        let mut app = app(&"x\n".repeat(1000));
        let (rows, cursor) = screen(&mut app, 20, 4);
        assert_eq!(rows[0], "   1 x");
        assert_eq!(cursor, (5, 0));
    }

    #[test]
    fn the_gutter_is_dropped_when_there_is_no_room_for_text() {
        let mut app = app("abc");
        let (rows, cursor) = screen(&mut app, 4, 3);
        assert_eq!(rows[0], "abc");
        assert_eq!(cursor, (0, 0));
    }

    #[test]
    fn tiny_terminals_do_not_panic() {
        let mut app = app("abc");
        for (width, height) in [(1, 1), (1, 3), (10, 2)] {
            screen(&mut app, width, height);
        }
    }
}
