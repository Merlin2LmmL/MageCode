//! A full-screen overview: the shortcuts in effect, what MageCode can do and
//! what it knows about the open file.

use std::path::Path;

use magecode_core::{Buffer, Code, Command, Key, Keymap};
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Style;

use crate::{popup, view};

const MAGE: &str = r"
            ,
     *     /|
          / /
         / (     .
        /    \
   .   /  *   \
      /     [#]\
     /=[o]======\_
 _.-'   ,   `    `-._
(__.---._____.----__)
";
/// The picture's columns, including the gap after it.
const MAGE_WIDTH: u16 = 24;
/// The text needs this much room before the picture is shown next to it.
const TEXT_WIDTH: u16 = 56;

const FEATURES: &[&str] = &[
    "Safe saving that keeps permissions, symlinks and line endings",
    "Line numbers",
    "Undo and redo, a word at a time",
    "Selecting with Shift, copy, cut and paste",
    "Your own shortcuts, with chords and a leader key",
    "A pop-up showing which keys can follow",
    "Command palette",
];

const COMING: &[&str] = &[
    "Syntax highlighting: not yet, so no languages to list",
    "Terminal: not yet",
    "Run script: not yet",
];

/// Everything the spellbook reports on.
pub struct Facts<'a> {
    pub buffer: &'a Buffer,
    pub keymap: &'a Keymap,
    pub keymap_file: Option<&'a Path>,
    pub problems: &'a [String],
}

#[derive(Default)]
pub struct Spellbook {
    /// The first line of text shown.
    scroll: usize,
}

impl Spellbook {
    /// Returns false when the key closes the spellbook.
    pub fn key(&mut self, key: Key) -> bool {
        match key.code {
            Code::Escape => return false,
            Code::Up => self.scroll = self.scroll.saturating_sub(1),
            Code::Down => self.scroll += 1,
            Code::PageUp => self.scroll = self.scroll.saturating_sub(10),
            Code::PageDown => self.scroll += 10,
            Code::Home => self.scroll = 0,
            _ => {}
        }
        true
    }

    pub fn draw(&mut self, frame: &mut Frame, area: Rect, facts: &Facts) {
        let screen = frame.buffer_mut();
        let inside = popup::frame(screen, area, "Spellbook  (Esc closes, arrows scroll)");
        let mut text_area = inside;
        let mut lines = contents(facts);
        if inside.width >= MAGE_WIDTH + TEXT_WIDTH {
            let picture = Rect::new(inside.x, inside.y, MAGE_WIDTH, inside.height);
            for (row, art) in (0..).zip(MAGE.lines()) {
                popup::line(screen, picture, row, art, Style::new());
            }
            text_area.x += MAGE_WIDTH;
            text_area.width -= MAGE_WIDTH;
        } else {
            // No room beside the text, so the picture scrolls along above it.
            let picture = MAGE.lines().chain([""]);
            lines.splice(0..0, picture.map(|art| (art.to_string(), false)));
        }

        let height = usize::from(text_area.height);
        // Only drawing knows the height, so the end is enforced here.
        self.scroll = self.scroll.min(lines.len().saturating_sub(height));
        for (row, (text, heading)) in (0..text_area.height).zip(lines.iter().skip(self.scroll)) {
            let style = if *heading {
                Style::new().bold().underlined()
            } else {
                Style::new()
            };
            popup::line(screen, text_area, row, text, style);
        }
    }
}

/// The lines of text, each with whether it is a heading.
fn contents(facts: &Facts) -> Vec<(String, bool)> {
    let mut lines = Vec::new();
    let mut add = |text: String, heading: bool| lines.push((text, heading));

    add(format!("MageCode {}", env!("CARGO_PKG_VERSION")), false);
    add(String::new(), false);

    add("This file".to_string(), true);
    let buffer = facts.buffer;
    let name = match buffer.path() {
        Some(path) => printable(&path.display().to_string()),
        None => "[no name]".to_string(),
    };
    add(name, false);
    let count = buffer.line_count();
    let plural = if count == 1 { "" } else { "s" };
    let ending = if buffer.line_ending() == "\r\n" {
        "CRLF"
    } else {
        "LF"
    };
    add(
        format!("{count} line{plural}, {ending} line endings"),
        false,
    );
    let state = if buffer.is_modified() {
        "Has unsaved changes"
    } else {
        "No unsaved changes"
    };
    add(state.to_string(), false);

    // Read from the keymap, so custom shortcuts show up as they are.
    for (heading, listed) in [("Spells", true), ("Moving and typing", false)] {
        add(String::new(), false);
        add(heading.to_string(), true);
        for &command in Command::ALL.iter().filter(|c| c.is_listed() == listed) {
            let shortcuts = facts.keymap.shortcuts(command);
            let shortcuts = if shortcuts.is_empty() {
                "(no shortcut)".to_string()
            } else {
                shortcuts.join(", ")
            };
            add(format!("{:<22} {shortcuts}", command.title()), false);
        }
    }
    add(format!("Leader key: {}", facts.keymap.leader), false);

    for (heading, entries) in [("Features", FEATURES), ("Coming later", COMING)] {
        add(String::new(), false);
        add(heading.to_string(), true);
        for entry in entries {
            add(entry.to_string(), false);
        }
    }

    add(String::new(), false);
    add("Keymap file".to_string(), true);
    if let Some(path) = facts.keymap_file {
        add(printable(&path.display().to_string()), false);
        add("Change it with: magecode --keymap".to_string(), false);
    }
    for problem in facts.problems {
        add(format!("Problem: {}", printable(problem)), false);
    }
    lines
}

/// Text from outside may contain control characters.
fn printable(text: &str) -> String {
    view::visible_part(text, 0, text.chars().count() * 4)
}
