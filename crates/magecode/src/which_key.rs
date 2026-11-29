//! While a shortcut is half pressed, shows which keys can follow.

use magecode_core::{Key, Keymap};
use ratatui::buffer::Buffer as Screen;
use ratatui::layout::Rect;
use ratatui::style::Style;

use crate::popup;

/// Draws in the bottom right corner of `area`.
pub fn draw(screen: &mut Screen, area: Rect, keymap: &Keymap, pressed: &[Key]) {
    let rows: Vec<String> = keymap
        .next_keys(pressed)
        .into_iter()
        .map(|(key, command)| {
            let does = command.map_or("more keys", |command| command.title());
            format!("{key}  {does}")
        })
        .collect();
    let title: Vec<String> = pressed.iter().map(Key::to_string).collect();
    let title = title.join(" ");

    let widest = rows.iter().chain([&title]).map(|r| r.chars().count()).max();
    // Room for the frame, and a blank on both sides of the title.
    let width = (widest.unwrap_or(0) + 4).min(area.width.into()) as u16;
    let height = (rows.len() + 2).min(area.height.into()) as u16;
    let corner = Rect::new(area.right() - width, area.bottom() - height, width, height);

    let inside = popup::frame(screen, corner, &title);
    for (row, text) in (0..).zip(&rows) {
        popup::line(screen, inside, row, text, Style::new());
    }
}
