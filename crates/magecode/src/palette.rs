//! The command palette: find a command by typing part of its name.

use magecode_core::{Code, Command, Key, Keymap};
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Style;

use crate::{popup, view};

#[derive(Default)]
pub struct Palette {
    query: String,
    selected: usize,
}

/// What a key press in the palette asks for.
pub enum Action {
    Stay,
    Close,
    Run(Command),
}

impl Palette {
    pub fn key(&mut self, key: Key) -> Action {
        let found = matching(&self.query);
        match key.code {
            Code::Escape => return Action::Close,
            Code::Enter => {
                return match found.get(self.selected) {
                    Some(&command) => Action::Run(command),
                    None => Action::Stay,
                };
            }
            Code::Up => self.selected = self.selected.saturating_sub(1),
            Code::Down => {
                self.selected = (self.selected + 1).min(found.len().saturating_sub(1));
            }
            Code::Backspace => {
                self.query.pop();
                self.selected = 0;
            }
            Code::Char(c) if !key.ctrl && !key.alt => self.add(&c.to_string()),
            _ => {}
        }
        Action::Stay
    }

    pub fn add(&mut self, text: &str) {
        self.query.extend(text.chars().filter(|c| !c.is_control()));
        self.selected = 0;
    }

    /// Draws near the top of `area` and puts the cursor into the search field.
    pub fn draw(&self, frame: &mut Frame, area: Rect, keymap: &Keymap) {
        let found = matching(&self.query);
        let width = area.width.min(60);
        // The frame and the search field take three rows.
        let height = (found.len().max(1) as u16 + 3).min(area.height);
        let left = area.x + (area.width - width) / 2;
        let spot = Rect::new(left, area.y, width, height);

        let screen = frame.buffer_mut();
        let inside = popup::frame(screen, spot, "Commands");
        popup::line(
            screen,
            inside,
            0,
            &format!("> {}", self.query),
            Style::new(),
        );
        if found.is_empty() {
            popup::line(screen, inside, 1, "No matching command", Style::new().dim());
        }

        let rows = usize::from(inside.height.saturating_sub(1));
        let first = view::scroll_to(0, self.selected, rows.max(1));
        for (row, (index, command)) in (1..).zip(found.iter().enumerate().skip(first)) {
            let shortcut = keymap.shortcut(*command).unwrap_or_default();
            // Title on the left, shortcut against the right edge.
            let space = usize::from(inside.width).saturating_sub(shortcut.chars().count() + 1);
            let text = format!("{:<space$} {shortcut}", command.title());
            let style = if index == self.selected {
                Style::new().reversed()
            } else {
                Style::new()
            };
            popup::line(screen, inside, row, &text, style);
        }

        let typed = (self.query.chars().count() + 2) as u16;
        if inside.width > 0 && inside.height > 0 {
            frame.set_cursor_position((inside.x + typed.min(inside.width - 1), inside.y));
        }
    }
}

/// The commands whose title or name fits `query`: first those containing it as
/// written, then those that merely have its letters in that order.
fn matching(query: &str) -> Vec<Command> {
    let query = query.trim().to_lowercase();
    let mut found: Vec<(u8, Command)> = Command::ALL
        .iter()
        .filter(|&&command| command.is_listed() && command != Command::Palette)
        .filter_map(|&command| {
            let title = command.title().to_lowercase();
            if title.contains(&query) || command.name().contains(&query) {
                Some((0, command))
            } else if has_in_order(&title, &query) {
                Some((1, command))
            } else {
                None
            }
        })
        .collect();
    found.sort_by_key(|(rank, _)| *rank);
    found.into_iter().map(|(_, command)| command).collect()
}

fn has_in_order(text: &str, letters: &str) -> bool {
    let mut text = text.chars();
    letters
        .chars()
        .filter(|c| !c.is_whitespace())
        .all(|wanted| text.any(|c| c == wanted))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn direct_matches_come_before_scattered_letters() {
        let found = matching("co");
        assert_eq!(found.first(), Some(&Command::Copy));
    }

    #[test]
    fn letters_must_appear_in_order() {
        assert!(matching("slal").contains(&Command::SelectAll));
        assert!(!matching("lles").contains(&Command::SelectAll));
    }
}
