# MageCode

A code editor that runs in your terminal, written in Rust. It works the way you expect from an editor like VS Code (just type, Ctrl+S, Ctrl+C and Ctrl+V, Shift to select), and you can reshape its shortcuts with key chains and a leader key if you like it a bit more like Vim.

```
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
```

> **Early version.** MageCode edits one file at a time. It has **no syntax highlighting, search, tabs or built-in terminal yet**. See [what is planned](#what-is-planned).

## Contents

- [What it can do](#what-it-can-do)
- [Install](#install)
- [First steps](#first-steps)
- [Shortcuts](#shortcuts)
- [Your own shortcuts](#your-own-shortcuts)
- [Files and safety](#files-and-safety)
- [Troubleshooting](#troubleshooting)
- [What is planned](#what-is-planned)
- [Working on MageCode](#working-on-magecode)

## What it can do

- **Normal editing:** type right away, no modes to learn. Line numbers on the left.
- **Undo and redo** that work on a word at a time instead of a single letter.
- **Selecting, copy, cut and paste** with the system clipboard.
- **Your own shortcuts**, including keys pressed one after another and a leader key.
- **A key pop-up** that shows what can follow when a shortcut is half pressed.
- **A command palette** to find anything by name.
- **The spellbook**, an overview of your current shortcuts, the features and the open file.
- **Careful saving** that avoids half-written files.

## Install

MageCode is made for Linux.

### Download a release

The ready-made build is for 64-bit Intel and AMD processors (x86_64). It is statically linked, so it doesn't depend on your distribution's library versions.

1. Open the [latest release](https://github.com/Merlin2LmmL/MageCode/releases/latest) and download the `.tar.gz` file and its `.sha256` file into the same folder.
2. In that folder, check the download. It should print `OK`:

```sh
sha256sum -c magecode-*.sha256
```

3. Unpack it:

```sh
tar -xzf magecode-*.tar.gz
```

4. Put the program somewhere on your `PATH`:

```sh
install -Dm755 magecode-*/magecode ~/.local/bin/magecode
```

If your shell then says `command not found`, add `~/.local/bin` to your `PATH`, or log out and in again.

### Build it yourself

You need Git and a recent stable version of [Rust](https://www.rust-lang.org/tools/install).

```sh
git clone https://github.com/Merlin2LmmL/MageCode.git
cd MageCode
cargo install --path crates/magecode
```

This installs `magecode` into `~/.cargo/bin`.

### A shorter name (optional)

If you installed the release and want to type `mgc` instead:

```sh
ln -s magecode ~/.local/bin/mgc
```

## First steps

Open a file:

```sh
magecode notes.txt
```

A file that doesn't exist yet opens empty and is created the first time you save. MageCode always needs a file name.

1. Type. Move around with the arrow keys, Home, End, Page Up and Page Down.
2. Press **Ctrl+S** to save.
3. Press **Ctrl+Q** to quit. With unsaved changes you have to quit twice, and the second time throws them away.

The bottom of the screen shows the file name, whether it has unsaved changes, the cursor's line and column, and the most important shortcuts. If you forget something, press **Ctrl+G** for the spellbook.

## Shortcuts

These are the defaults. In the table, **Leader** means the leader key, which is **Ctrl+Space** unless you change it. "Leader, W" means: press Ctrl+Space, let go, then press W.

| Action | Shortcuts |
|---|---|
| Save | Ctrl+S, or Leader, W |
| Quit | Ctrl+Q, or Leader, Q |
| Undo | Ctrl+Z, or Leader, U |
| Redo | Ctrl+Y, or Leader, Y |
| Select all | Ctrl+A, or Leader, A |
| Copy | Ctrl+C |
| Cut | Ctrl+X |
| Paste | Ctrl+V |
| Command palette | F1, Ctrl+Shift+P (not in every terminal), or Leader, P |
| Spellbook | Ctrl+G, or Leader, M |
| Move the cursor | Arrows, Home, End, Page Up, Page Down |
| Select | Hold Shift while moving the cursor |

**Editing details**

- Typing or pasting while text is selected replaces it.
- Copy and cut with nothing selected take the whole line. Pasting it inserts it where the cursor is.
- Tab inserts a tab character, shown four columns wide.

**While a shortcut is half pressed**, a box in the bottom right corner lists the keys that can follow. Press Esc to cancel.

**In the command palette**, type part of a command's name, choose with Up and Down, and press Enter. Each command is listed with its shortcut. Esc closes it.

**In the spellbook**, scroll with the arrows, Page Up, Page Down and Home. Esc or Ctrl+G closes it. It shows the shortcuts that are really in effect, including your own, and any mistakes found in your keymap file.

## Your own shortcuts

Run this to open your keymap file:

```sh
magecode --keymap
```

The file is `~/.config/magecode/keymap.toml` (or under `$XDG_CONFIG_HOME` if you set that). If it doesn't exist, it is created with examples and a list of all commands. **Saving it inside MageCode applies it right away.** What you write is added on top of the default shortcuts.

```toml
# The key that "<leader>" stands for.
leader = "alt+space"

[keys]
"ctrl+k ctrl+s" = "file.save"     # two keys, one after the other
"<leader> h" = "cursor.left"      # leader, then H
"alt+j" = "cursor.down"
"ctrl+y" = "none"                 # removes a shortcut
```

**How to write keys**

- Modifiers are `ctrl`, `alt` and `shift`, joined with `+`.
- Named keys are `space`, `enter`, `tab`, `backspace`, `delete`, `insert`, `esc`, `left`, `right`, `up`, `down`, `home`, `end`, `pageup`, `pagedown`, and `f1` to `f24`.
- A space between keys means "one after the other".

**Rules**

- A new shortcut replaces any shortcut it would clash with. For example, binding `ctrl+k` alone removes every chain that starts with Ctrl+K.
- A shortcut can't start with a plain character, because you could no longer type that character. The same goes for the leader key.
- You can't lock yourself in: if nothing is left to quit with, Ctrl+Q works again.
- A mistake in one entry is reported and the other entries still apply. If the file isn't valid TOML at all, you get the default shortcuts.

### Commands

| Name | What it does |
|---|---|
| `file.save` | Save |
| `app.quit` | Quit |
| `edit.undo`, `edit.redo` | Undo, redo |
| `edit.select_all` | Select all |
| `edit.copy`, `edit.cut`, `edit.paste` | Clipboard |
| `palette.open` | Open the command palette |
| `spellbook.open` | Open the spellbook |
| `edit.newline`, `edit.indent` | New line, insert a tab |
| `edit.backspace`, `edit.delete` | Delete backwards, delete forwards |
| `cursor.left`, `cursor.right`, `cursor.up`, `cursor.down` | Move the cursor |
| `cursor.line_start`, `cursor.line_end` | Jump to the start or end of the line |
| `cursor.page_up`, `cursor.page_down` | Move a page |
| `select.left`, `select.right`, `select.up`, `select.down` | Extend the selection |
| `select.line_start`, `select.line_end` | Select to the start or end of the line |
| `select.page_up`, `select.page_down` | Select a page |

## Files and safety

- Saving writes to a temporary file first and then swaps it in, so a failed save doesn't leave half a file.
- File permissions are kept, and saving through a symlink changes the file it points to without replacing the link.
- Read-only files are not overwritten.
- Only UTF-8 text files can be opened.
- Windows line endings (CRLF) stay as they are.
- Control characters in a file are shown as a replacement symbol, so they can't send commands to your terminal.
- MageCode has no autosave and no backup files. It also doesn't notice when another program changes the open file, so saving overwrites that change.

## Troubleshooting

**A shortcut does nothing.** Your terminal or desktop may be using that key itself, so MageCode never sees it. F1 often opens a terminal's own help: use Leader, P instead. Ctrl+Space is sometimes taken by input method switching: set another `leader` in your keymap file.

**Ctrl+Shift+P doesn't open the palette.** Many terminals can't tell it apart from Ctrl+P. It needs a terminal that supports the [kitty keyboard protocol](https://sw.kovidgoyal.net/kitty/keyboard-protocol/).

**"Copied only inside MageCode: no system clipboard."** MageCode couldn't reach a desktop clipboard, which is normal over SSH. Copy and paste still work within the editor.

**Copied text is gone after quitting.** On Linux the program that copied usually has to keep running to hand the text over. A clipboard manager keeps it for you.

## What is planned

None of this exists yet:

1. Syntax highlighting
2. A built-in terminal panel
3. A run script for each project, started with one key
4. Tabs, a file finder and project search
5. Downloadable language packages, and later error checking and completion
6. An optional Vim-like modal mode

## Working on MageCode

The code is a Cargo workspace with two parts:

- `crates/magecode-core`: text, files, undo, commands and shortcuts. It knows nothing about the screen.
- `crates/magecode`: the terminal interface.

Run it from source, and run the checks:

```sh
cargo run -p magecode -- README.md
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --check
```

It is built on [ratatui](https://ratatui.rs), [ropey](https://github.com/cessen/ropey) and [arboard](https://github.com/1Password/arboard).
