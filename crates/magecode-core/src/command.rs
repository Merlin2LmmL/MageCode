//! Everything the user can trigger, by name.

/// Defines the commands with the name used in the keymap file, the title shown
/// to people, and whether the command palette lists them.
macro_rules! commands {
    ($($variant:ident, $name:literal, $title:literal, $listed:literal;)*) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Command {
            $($variant,)*
        }

        impl Command {
            pub const ALL: &[Command] = &[$(Command::$variant,)*];

            pub fn name(self) -> &'static str {
                match self {
                    $(Command::$variant => $name,)*
                }
            }

            pub fn title(self) -> &'static str {
                match self {
                    $(Command::$variant => $title,)*
                }
            }

            /// False for typing and cursor keys, which nobody picks from a list.
            pub fn is_listed(self) -> bool {
                match self {
                    $(Command::$variant => $listed,)*
                }
            }
        }
    };
}

commands! {
    Save, "file.save", "Save", true;
    Quit, "app.quit", "Quit", true;
    Undo, "edit.undo", "Undo", true;
    Redo, "edit.redo", "Redo", true;
    SelectAll, "edit.select_all", "Select all", true;
    Copy, "edit.copy", "Copy", true;
    Cut, "edit.cut", "Cut", true;
    Paste, "edit.paste", "Paste", true;
    Palette, "palette.open", "Open command palette", true;
    Spellbook, "spellbook.open", "Open the spellbook", true;
    Newline, "edit.newline", "New line", false;
    Indent, "edit.indent", "Insert tab", false;
    Backspace, "edit.backspace", "Delete backwards", false;
    Delete, "edit.delete", "Delete forwards", false;
    Left, "cursor.left", "Cursor left", false;
    Right, "cursor.right", "Cursor right", false;
    Up, "cursor.up", "Cursor up", false;
    Down, "cursor.down", "Cursor down", false;
    LineStart, "cursor.line_start", "Cursor to line start", false;
    LineEnd, "cursor.line_end", "Cursor to line end", false;
    PageUp, "cursor.page_up", "Page up", false;
    PageDown, "cursor.page_down", "Page down", false;
    SelectLeft, "select.left", "Select left", false;
    SelectRight, "select.right", "Select right", false;
    SelectUp, "select.up", "Select up", false;
    SelectDown, "select.down", "Select down", false;
    SelectLineStart, "select.line_start", "Select to line start", false;
    SelectLineEnd, "select.line_end", "Select to line end", false;
    SelectPageUp, "select.page_up", "Select a page up", false;
    SelectPageDown, "select.page_down", "Select a page down", false;
}

impl Command {
    pub fn from_name(name: &str) -> Option<Command> {
        Command::ALL.iter().copied().find(|c| c.name() == name)
    }
}
