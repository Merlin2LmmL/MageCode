use std::fs;
use std::io::ErrorKind;
use std::path::PathBuf;

use magecode_core::{Buffer, Code, Command, Key, Keymap, Lookup};
use ratatui::Frame;
use ratatui::crossterm::event::KeyEvent;
use ratatui::layout::Rect;
use ratatui::style::Style;

use crate::clipboard::{Clipboard, SystemClipboard};
use crate::palette::{Action, Palette};
use crate::spellbook::{Facts, Spellbook};
use crate::{input, view, which_key};

/// The commands named in the bottom line, most important first.
const HELP: &[(Command, &str)] = &[
    (Command::Save, "Save"),
    (Command::Quit, "Quit"),
    (Command::Palette, "Commands"),
    (Command::Spellbook, "Spellbook"),
    (Command::Undo, "Undo"),
    (Command::Redo, "Redo"),
    (Command::Copy, "Copy"),
    (Command::Cut, "Cut"),
    (Command::Paste, "Paste"),
];
/// Status bar and message line.
const BOTTOM_ROWS: u16 = 2;

pub struct App {
    pub buffer: Buffer,
    pub keymap: Keymap,
    pub clipboard: Box<dyn Clipboard>,
    /// What is wrong with the keymap file.
    pub problems: Vec<String>,
    keymap_file: Option<PathBuf>,
    pub should_quit: bool,
    /// Replaces the key help until the next key press.
    message: Option<String>,
    /// Set after Ctrl+Q on unsaved changes; a second Ctrl+Q then quits.
    quit_armed: bool,
    /// First visible line and first visible screen column.
    scroll_line: usize,
    scroll_col: usize,
    palette: Option<Palette>,
    spellbook: Option<Spellbook>,
    /// The keys of a shortcut pressed so far.
    pending: Vec<Key>,
    /// Height of the text area at the last draw, used for paging.
    page_height: usize,
}

impl App {
    pub fn new(buffer: Buffer) -> Self {
        App {
            buffer,
            keymap: Keymap::default(),
            clipboard: Box::new(SystemClipboard::offline()),
            problems: Vec::new(),
            keymap_file: None,
            should_quit: false,
            message: None,
            quit_armed: false,
            scroll_line: 0,
            scroll_col: 0,
            palette: None,
            spellbook: None,
            pending: Vec::new(),
            page_height: 1,
        }
    }

    pub fn handle_key(&mut self, event: KeyEvent) {
        let Some(key) = input::key(event) else {
            return;
        };
        if let Some(spellbook) = &mut self.spellbook {
            let toggled = self.keymap.lookup(&[key]) == Lookup::Run(Command::Spellbook);
            if toggled || !spellbook.key(key) {
                self.spellbook = None;
            }
            return;
        }
        if let Some(palette) = &mut self.palette {
            // The key that opens the palette closes it again.
            if self.keymap.lookup(&[key]) == Lookup::Run(Command::Palette) {
                self.palette = None;
                return;
            }
            match palette.key(key) {
                Action::Stay => {}
                Action::Close => self.palette = None,
                Action::Run(command) => {
                    self.palette = None;
                    self.run(command);
                }
            }
            return;
        }
        if self.pending.is_empty() {
            self.message = None;
        } else if key.code == Code::Escape {
            self.pending.clear();
            return;
        }
        self.pending.push(key);
        match self.keymap.lookup(&self.pending) {
            Lookup::Prefix => {}
            Lookup::Run(command) => {
                self.pending.clear();
                self.run(command);
            }
            Lookup::Nothing => {
                let pressed = std::mem::take(&mut self.pending);
                match pressed[..] {
                    [key] => self.unbound(key),
                    _ => {
                        let keys: Vec<String> = pressed.iter().map(Key::to_string).collect();
                        self.message = Some(format!("No shortcut for {}", keys.join(" ")));
                    }
                }
            }
        }
    }

    /// A key on its own that isn't a shortcut.
    fn unbound(&mut self, key: Key) {
        match key.code {
            Code::Char(c) if !key.ctrl && !key.alt => {
                self.quit_armed = false;
                self.buffer.insert_char(c);
            }
            // Holding shift shouldn't stop these from working.
            Code::Enter | Code::Backspace | Code::Delete if key.shift => {
                let unshifted = Key {
                    shift: false,
                    ..key
                };
                if let Lookup::Run(command) = self.keymap.lookup(&[unshifted]) {
                    self.run(command);
                }
            }
            _ => {}
        }
    }

    /// Takes shortcuts from `path`, now and every time it is saved from here.
    pub fn use_keymap_file(&mut self, path: PathBuf) {
        self.keymap_file = Some(path);
        self.load_keymap();
    }

    fn load_keymap(&mut self) {
        let Some(path) = &self.keymap_file else {
            return;
        };
        (self.keymap, self.problems) = match fs::read_to_string(path) {
            Ok(text) => Keymap::from_config(&text),
            Err(error) if error.kind() == ErrorKind::NotFound => (Keymap::default(), Vec::new()),
            Err(error) => (Keymap::default(), vec![error.to_string()]),
        };
        if let Some(first) = self.problems.first() {
            let more = match self.problems.len() - 1 {
                0 => String::new(),
                n => format!(" (and {n} more)"),
            };
            self.message = Some(format!("keymap.toml: {first}{more}"));
        }
    }

    fn is_editing_keymap(&self) -> bool {
        // Compared by what they point to, as the paths may be written differently.
        let resolve = |path: &PathBuf| fs::canonicalize(path).ok();
        match (self.buffer.path(), &self.keymap_file) {
            (Some(edited), Some(keymap)) => {
                resolve(edited).is_some_and(|edited| resolve(keymap) == Some(edited))
            }
            _ => false,
        }
    }

    pub fn run(&mut self, command: Command) {
        // Any other command cancels a pending quit.
        let quit_armed = std::mem::take(&mut self.quit_armed);
        let page = self.page_height;
        let buffer = &mut self.buffer;
        let up_a_page = |b: &mut Buffer| (0..page).for_each(|_| b.move_up());
        let down_a_page = |b: &mut Buffer| (0..page).for_each(|_| b.move_down());
        match command {
            Command::Save => self.save(),
            Command::Quit => self.quit(quit_armed),
            Command::Undo => buffer.undo(),
            Command::Redo => buffer.redo(),
            Command::SelectAll => buffer.select_all(),
            Command::Copy => {
                let text = buffer.copy_text();
                self.copy(&text);
            }
            Command::Cut => {
                let text = buffer.cut();
                self.copy(&text);
            }
            Command::Paste => {
                if let Some(text) = self.clipboard.get() {
                    buffer.insert_text(&text);
                }
            }
            Command::Palette => self.palette = Some(Palette::default()),
            Command::Spellbook => self.spellbook = Some(Spellbook::default()),
            Command::Newline => buffer.insert_newline(),
            Command::Indent => buffer.insert_char('\t'),
            Command::Backspace => buffer.backspace(),
            Command::Delete => buffer.delete(),
            Command::Left => buffer.move_left(),
            Command::Right => buffer.move_right(),
            Command::Up => buffer.move_up(),
            Command::Down => buffer.move_down(),
            Command::LineStart => buffer.move_home(),
            Command::LineEnd => buffer.move_end(),
            Command::PageUp => up_a_page(buffer),
            Command::PageDown => down_a_page(buffer),
            Command::SelectLeft => buffer.extend_selection(Buffer::move_left),
            Command::SelectRight => buffer.extend_selection(Buffer::move_right),
            Command::SelectUp => buffer.extend_selection(Buffer::move_up),
            Command::SelectDown => buffer.extend_selection(Buffer::move_down),
            Command::SelectLineStart => buffer.extend_selection(Buffer::move_home),
            Command::SelectLineEnd => buffer.extend_selection(Buffer::move_end),
            Command::SelectPageUp => buffer.extend_selection(up_a_page),
            Command::SelectPageDown => buffer.extend_selection(down_a_page),
        }
    }

    pub fn paste(&mut self, text: &str) {
        self.quit_armed = false;
        self.pending.clear();
        self.message = None;
        match &mut self.palette {
            Some(palette) => palette.add(text),
            // There is nothing to paste into while the spellbook is open.
            None if self.spellbook.is_none() => self.buffer.insert_text(text),
            None => {}
        }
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
            let help;
            let message = match &self.message {
                Some(message) => message,
                None => {
                    help = self.help_text();
                    &help
                }
            };
            screen.set_stringn(
                0,
                status.y + 1,
                message,
                usize::from(area.width),
                Style::new(),
            );
        }

        if !self.pending.is_empty() {
            let text_area = Rect::new(0, 0, area.width, text_height);
            which_key::draw(screen, text_area, &self.keymap, &self.pending);
        }

        if let Some(spellbook) = &mut self.spellbook {
            let facts = Facts {
                buffer: &self.buffer,
                keymap: &self.keymap,
                keymap_file: self.keymap_file.as_deref(),
                problems: &self.problems,
            };
            let text_area = Rect::new(0, 0, area.width, text_height);
            spellbook.draw(frame, text_area, &facts);
        } else if let Some(palette) = &self.palette {
            let text_area = Rect::new(0, 0, area.width, text_height);
            palette.draw(frame, text_area, &self.keymap);
        } else if text_height > 0 {
            // Both offsets are smaller than the area, so they fit in a u16.
            frame.set_cursor_position((
                gutter + (screen_col - self.scroll_col) as u16,
                (line - self.scroll_line) as u16,
            ));
        }
    }

    fn help_text(&self) -> String {
        let entries: Vec<String> = HELP
            .iter()
            .filter_map(|&(command, label)| {
                let keys = self.keymap.shortcut(command)?;
                Some(format!("{keys} {label}"))
            })
            .collect();
        entries.join("  ")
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
        if let Err(error) = self.buffer.save() {
            self.message = Some(format!("Save failed: {error:#}"));
        } else if self.is_editing_keymap() {
            self.message = Some("Saved and applied".to_string());
            self.load_keymap();
        } else {
            self.message = Some("Saved".to_string());
        }
    }

    fn quit(&mut self, confirmed: bool) {
        if confirmed || !self.buffer.is_modified() {
            self.should_quit = true;
        } else {
            self.quit_armed = true;
            self.message = Some("Unsaved changes. Quit again to discard them.".to_string());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use ratatui::crossterm::event::{KeyCode, KeyModifiers};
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
    fn custom_shortcuts_run_their_command() {
        let mut app = app("");
        app.keymap.bind(keys("ctrl+k ctrl+u"), Command::Undo);
        press(&mut app, KeyCode::Char('a'));
        ctrl(&mut app, 'k');
        ctrl(&mut app, 'u');
        assert_eq!(app.buffer.text(), "");
    }

    fn leader(app: &mut App, c: char) {
        ctrl(app, ' ');
        press(app, KeyCode::Char(c));
    }

    #[test]
    fn keys_inside_a_chord_are_not_typed() {
        let mut app = app("");
        leader(&mut app, 'a');
        assert_eq!(app.buffer.text(), "");
    }

    #[test]
    fn an_unknown_chord_says_so_and_types_nothing() {
        let mut app = app("");
        leader(&mut app, 'z');
        assert_eq!(app.buffer.text(), "");
        assert!(screen(&mut app, 80, 4).0[3].contains("No shortcut for Ctrl+Space z"));
        press(&mut app, KeyCode::Char('z'));
        assert_eq!(app.buffer.text(), "z");
    }

    #[test]
    fn escape_cancels_a_chord() {
        let mut app = app("");
        ctrl(&mut app, ' ');
        press(&mut app, KeyCode::Esc);
        press(&mut app, KeyCode::Char('a'));
        assert_eq!(app.buffer.text(), "a");
    }

    #[test]
    fn shift_does_not_stop_backspace_and_enter_from_working() {
        let mut app = app("");
        press(&mut app, KeyCode::Char('a'));
        shift(&mut app, KeyCode::Enter);
        shift(&mut app, KeyCode::Backspace);
        assert_eq!(app.buffer.text(), "a");
        shift(&mut app, KeyCode::BackTab);
        assert_eq!(app.buffer.text(), "a");
    }

    #[test]
    fn quitting_through_the_leader_also_asks_twice() {
        let mut app = app("");
        press(&mut app, KeyCode::Char('a'));
        leader(&mut app, 'q');
        assert!(!app.should_quit);
        leader(&mut app, 'q');
        assert!(app.should_quit);
    }

    #[test]
    fn the_key_help_follows_the_keymap() {
        let mut app = app("");
        app.keymap = Keymap::default();
        app.keymap.unbind(&keys("ctrl+s"));
        app.keymap.bind(keys("f5"), Command::Save);
        let help = screen(&mut app, 100, 4).0[3].clone();
        assert!(
            help.contains("Ctrl+Space w") || help.contains("F5 Save"),
            "{help}"
        );
        assert!(!help.contains("Ctrl+S "), "{help}");
    }

    fn keys(text: &str) -> Vec<Key> {
        magecode_core::parse_sequence(text, Keymap::default().leader).unwrap()
    }

    #[test]
    fn the_keymap_file_is_loaded_and_problems_are_shown() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("keymap.toml");
        std::fs::write(&file, "[keys]\n\"f5\" = \"file.save\"\n\"f6\" = \"nope\"\n").unwrap();
        let mut app = app("");
        app.use_keymap_file(file);
        assert_eq!(app.keymap.lookup(&keys("f5")), Lookup::Run(Command::Save));
        assert!(screen(&mut app, 100, 4).0[3].contains("keymap.toml: \"f6\""));
    }

    #[test]
    fn a_missing_keymap_file_is_fine() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = app("");
        app.use_keymap_file(dir.path().join("keymap.toml"));
        assert!(app.problems.is_empty());
        assert!(screen(&mut app, 80, 4).0[3].contains("Ctrl+S Save"));
    }

    #[test]
    fn saving_the_keymap_file_applies_it_right_away() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("keymap.toml");
        let mut app = App::new(Buffer::open(&file).unwrap());
        app.use_keymap_file(file);
        app.paste("[keys]\n\"f5\" = \"edit.undo\"\n");
        ctrl(&mut app, 's');
        assert_eq!(app.keymap.lookup(&keys("f5")), Lookup::Run(Command::Undo));
        assert!(screen(&mut app, 80, 4).0[3].contains("Saved and applied"));
    }

    #[test]
    fn saving_other_files_leaves_the_keymap_alone() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = App::new(Buffer::open(&dir.path().join("other.toml")).unwrap());
        app.use_keymap_file(dir.path().join("keymap.toml"));
        app.keymap.bind(keys("f5"), Command::Undo);
        ctrl(&mut app, 's');
        assert_eq!(app.keymap.lookup(&keys("f5")), Lookup::Run(Command::Undo));
    }

    fn whole_screen(app: &mut App, width: u16, height: u16) -> String {
        screen(app, width, height).0.join("\n")
    }

    #[test]
    fn a_started_chord_shows_which_keys_can_follow() {
        let mut app = app("");
        app.keymap.bind(keys("<leader> g s"), Command::Save);
        assert!(!whole_screen(&mut app, 60, 16).contains("Select all"));
        ctrl(&mut app, ' ');
        let shown = whole_screen(&mut app, 60, 16);
        assert!(shown.contains(" Ctrl+Space "), "{shown}");
        assert!(shown.contains("a  Select all"), "{shown}");
        assert!(shown.contains("g  more keys"), "{shown}");
        press(&mut app, KeyCode::Esc);
        assert!(!whole_screen(&mut app, 60, 16).contains("Select all"));
    }

    #[test]
    fn popups_fit_into_tiny_terminals() {
        let mut app = app("abc");
        ctrl(&mut app, ' ');
        for (width, height) in [(1, 1), (5, 3), (10, 2), (30, 4)] {
            screen(&mut app, width, height);
        }
    }

    fn type_keys(app: &mut App, text: &str) {
        text.chars().for_each(|c| press(app, KeyCode::Char(c)));
    }

    #[test]
    fn the_palette_lists_commands_with_their_shortcuts() {
        let mut app = app("");
        press(&mut app, KeyCode::F(1));
        let shown = whole_screen(&mut app, 80, 24);
        assert!(shown.contains(" Commands "), "{shown}");
        let save = shown.lines().find(|l| l.contains("Save")).unwrap();
        assert!(save.contains("Ctrl+S"), "{save}");
        assert!(!shown.contains("Cursor left"), "{shown}");
        assert!(!shown.contains("Open command palette"), "{shown}");
    }

    #[test]
    fn typing_in_the_palette_filters_and_enter_runs() {
        let mut app = app("abc");
        press(&mut app, KeyCode::F(1));
        type_keys(&mut app, "sel al");
        let shown = whole_screen(&mut app, 80, 24);
        assert!(shown.contains("> sel al"), "{shown}");
        // The key help at the bottom names Undo too.
        let above_help: Vec<&str> = shown.lines().take(22).collect();
        assert!(!above_help.join("\n").contains("Undo"), "{shown}");
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.buffer.selected_text().as_deref(), Some("abc"));
        assert_eq!(app.buffer.text(), "abc");
        assert!(!whole_screen(&mut app, 80, 24).contains("┌ Commands "));
    }

    #[test]
    fn arrows_choose_in_the_palette_and_escape_closes_it() {
        let mut app = app("");
        press(&mut app, KeyCode::Char('a'));
        leader(&mut app, 'p');
        type_keys(&mut app, "do");
        // "Undo" and "Redo", in the order of the command list.
        press(&mut app, KeyCode::Down);
        press(&mut app, KeyCode::Down);
        press(&mut app, KeyCode::Up);
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.buffer.text(), "");
        press(&mut app, KeyCode::F(1));
        press(&mut app, KeyCode::Esc);
        press(&mut app, KeyCode::Char('b'));
        assert_eq!(app.buffer.text(), "b");
    }

    #[test]
    fn a_search_without_results_runs_nothing() {
        let mut app = app("abc");
        press(&mut app, KeyCode::F(1));
        type_keys(&mut app, "zzzz");
        assert!(whole_screen(&mut app, 80, 24).contains("No matching command"));
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Backspace);
        assert_eq!(app.buffer.text(), "abc");
    }

    #[test]
    fn a_short_terminal_scrolls_the_palette_to_the_choice() {
        let mut app = app("");
        press(&mut app, KeyCode::F(1));
        for _ in 0..20 {
            press(&mut app, KeyCode::Down);
        }
        let last = Command::ALL
            .iter()
            .rev()
            .find(|c| c.is_listed() && **c != Command::Palette);
        let shown = whole_screen(&mut app, 60, 8);
        assert!(shown.contains(last.unwrap().title()), "{shown}");
        for (width, height) in [(1, 1), (5, 3), (12, 4)] {
            screen(&mut app, width, height);
        }
    }

    #[test]
    fn the_spellbook_shows_a_mage_shortcuts_features_and_the_file() {
        let mut app = app("a\r\nb");
        ctrl(&mut app, 'g');
        let shown = whole_screen(&mut app, 100, 80);
        for expected in [
            "Spellbook",
            "/=[o]======",
            "[no name]",
            "2 lines, CRLF line endings",
            "Spells",
            "Moving and typing",
            "Leader key: Ctrl+Space",
            "Features",
            "Syntax highlighting: not yet",
            "Run script: not yet",
        ] {
            assert!(shown.contains(expected), "missing {expected:?}\n{shown}");
        }
    }

    #[test]
    fn the_spellbook_shows_the_shortcuts_that_apply_now() {
        let mut app = app("");
        app.keymap.unbind(&keys("ctrl+s"));
        app.keymap.bind(keys("alt+j"), Command::Down);
        ctrl(&mut app, 'g');
        let shown = whole_screen(&mut app, 100, 80);
        let row = |title: &str| {
            let found = shown.lines().find(|l| l.contains(title));
            found
                .unwrap_or_else(|| panic!("no {title}\n{shown}"))
                .to_string()
        };
        // Not just "Ctrl+S", which is also how "Ctrl+Space" starts.
        assert!(!row("Save").contains("Ctrl+S,"), "{shown}");
        assert!(row("Save").contains("Ctrl+Space w"), "{shown}");
        assert!(row("Cursor down").contains("Down, Alt+J"), "{shown}");
    }

    #[test]
    fn the_spellbook_lists_keymap_problems() {
        let mut app = app("");
        app.problems = vec!["something is off".to_string()];
        ctrl(&mut app, 'g');
        assert!(whole_screen(&mut app, 100, 80).contains("something is off"));
    }

    #[test]
    fn the_spellbook_scrolls_and_swallows_typing() {
        let mut app = app("abc");
        ctrl(&mut app, 'g');
        assert!(!whole_screen(&mut app, 100, 12).contains("Keymap file"));
        type_keys(&mut app, "xyz");
        app.paste("pasted");
        for _ in 0..200 {
            press(&mut app, KeyCode::Down);
        }
        assert!(whole_screen(&mut app, 100, 12).contains("Keymap file"));
        // Scrolling past the end must not need as many presses to come back.
        for _ in 0..12 {
            press(&mut app, KeyCode::PageUp);
        }
        assert!(whole_screen(&mut app, 100, 12).contains("1 line, LF"));
        press(&mut app, KeyCode::Esc);
        assert_eq!(app.buffer.text(), "abc");
        assert!(!whole_screen(&mut app, 100, 12).contains("┌ Spellbook"));
    }

    #[test]
    fn the_same_shortcut_closes_the_spellbook() {
        let mut app = app("");
        leader(&mut app, 'm');
        assert!(whole_screen(&mut app, 100, 30).contains("┌ Spellbook"));
        ctrl(&mut app, 'g');
        assert!(!whole_screen(&mut app, 100, 30).contains("┌ Spellbook"));
    }

    #[test]
    fn a_wide_spellbook_puts_the_picture_beside_the_text() {
        let mut app = app("");
        ctrl(&mut app, 'g');
        let shown = whole_screen(&mut app, 82, 30);
        let beside = shown.lines().find(|l| l.contains("/=[o]======")).unwrap();
        assert!(
            beside.contains("2 lines")
                || beside.contains("1 line")
                || beside.contains("changes")
                || beside.contains("Spells")
                || beside.contains("Save"),
            "{shown}"
        );
    }

    #[test]
    fn a_narrow_spellbook_puts_the_picture_above_the_text() {
        let mut app = app("");
        ctrl(&mut app, 'g');
        for width in [80, 50] {
            let shown = whole_screen(&mut app, width, 30);
            let row_of = |wanted: &str| shown.lines().position(|l| l.contains(wanted));
            let picture = row_of("/=[o]======").expect(&shown);
            assert!(picture < row_of("[no name]").expect(&shown), "{shown}");
        }
        for (width, height) in [(1, 1), (5, 3), (80, 4)] {
            screen(&mut app, width, height);
        }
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
