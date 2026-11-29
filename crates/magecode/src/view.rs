//! Turns lines of the file into what is shown on screen.

use std::ops::Range;

use unicode_width::UnicodeWidthChar;

const TAB_WIDTH: usize = 4;

/// What `c` looks like when it starts at screen column `at`: the character to
/// draw (`None` means blank cells) and the number of cells it takes.
fn cell(c: char, at: usize) -> (Option<char>, usize) {
    match c {
        '\t' => (None, TAB_WIDTH - at % TAB_WIDTH),
        // Raw control characters would be run by the terminal as commands.
        c if c.is_control() => (Some('\u{fffd}'), 1),
        c => (Some(c), c.width().unwrap_or(0)),
    }
}

/// Columns taken by the line numbers, including the blank after them. Zero when
/// the screen is too narrow to also show text.
pub fn gutter_width(line_count: usize, screen_width: u16) -> u16 {
    // At least three digits, so the text doesn't shift while a file is small.
    let width = line_count.to_string().len().max(3) as u16 + 1;
    if width < screen_width { width } else { 0 }
}

/// The screen column where the char at index `col` of `line` starts.
pub fn screen_col(line: &str, col: usize) -> usize {
    line.chars().take(col).fold(0, |at, c| at + cell(c, at).1)
}

/// The screen columns of line number `index` that a selection covers. The
/// selection is given as (line, column) of its start and end.
pub fn selected_cols(
    line: &str,
    index: usize,
    ((first, from), (last, to)): ((usize, usize), (usize, usize)),
) -> Option<Range<usize>> {
    if index < first || index > last {
        return None;
    }
    let start = if index == first {
        screen_col(line, from)
    } else {
        0
    };
    let end = if index == last {
        screen_col(line, to)
    } else {
        // One extra cell stands for the selected line break.
        screen_col(line, line.chars().count()) + 1
    };
    Some(start..end)
}

/// The part of `line` between screen columns `skip` and `skip + width`.
pub fn visible_part(line: &str, skip: usize, width: usize) -> String {
    let end = skip + width;
    let mut out = String::new();
    let mut at = 0;
    for c in line.chars() {
        let (shown, cells) = cell(c, at);
        let next = at + cells;
        if at >= end {
            break;
        }
        match shown {
            Some(shown) if at >= skip && next <= end => out.push(shown),
            // Tabs, and wide characters cut off at either edge, become blanks.
            _ => out.extend(std::iter::repeat_n(
                ' ',
                next.min(end).saturating_sub(at.max(skip)),
            )),
        }
        at = next;
    }
    out
}

/// Moves a scroll offset as little as needed so that `target` is visible in a
/// window of `size` cells.
pub fn scroll_to(offset: usize, target: usize, size: usize) -> usize {
    if target < offset {
        target
    } else if target >= offset + size {
        target + 1 - size
    } else {
        offset
    }
}
