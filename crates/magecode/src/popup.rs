//! Boxes drawn on top of the text.

use ratatui::buffer::Buffer as Screen;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::widgets::{Block, Clear, Widget};

/// Clears `area`, draws a titled frame around it and returns the space inside.
pub fn frame(screen: &mut Screen, area: Rect, title: &str) -> Rect {
    Clear.render(area, screen);
    let block = Block::bordered()
        .border_style(Style::new())
        .title(format!(" {title} "));
    let inside = block.inner(area);
    block.render(area, screen);
    inside
}

/// Writes one row of text, cut off at the edge of `area`.
pub fn line(screen: &mut Screen, area: Rect, row: u16, text: &str, style: Style) {
    if row < area.height {
        screen.set_stringn(area.x, area.y + row, text, area.width.into(), style);
    }
}
