# MageCode

My own code editor, written in Rust, running right in the terminal. My name is Merlin, so a mage code editor just fits.

![The spellbook in MageCode: a mage drawn in text, above the list of shortcuts](assets/screenshot.png)

It works like you'd expect from something like VS Code: you just type, Ctrl+S saves, Shift selects. If you want it to feel more like Vim, you can set up your own key chains with a leader key.

It's still early. There is **no syntax highlighting, search, tabs or built-in terminal yet**, and it edits one file at a time.

## Install

On 64-bit Linux (Intel or AMD):

```sh
curl -fsSL https://raw.githubusercontent.com/Merlin2LmmL/MageCode/main/install.sh | sh
```

It puts `magecode` (and the short version `mgc`) into `~/.local/bin`. Run it again to update. If you'd rather look before you run, here is [the script](install.sh).

With [Rust](https://www.rust-lang.org/tools/install) you can also build it yourself:

```sh
cargo install --git https://github.com/Merlin2LmmL/MageCode magecode
```

## Using it

```sh
mgc notes.txt
```

If the file doesn't exist yet, it gets created when you first save. If you built it with Cargo, the command is `magecode`.

| What | Keys |
|---|---|
| Save | Ctrl+S |
| Quit (twice if you have unsaved changes, which throws them away) | Ctrl+Q |
| Undo, redo | Ctrl+Z, Ctrl+Y |
| Select | Shift + arrows, Home, End, Page Up/Down |
| Select all | Ctrl+A |
| Copy, cut, paste (copy and cut take the whole line if nothing is selected) | Ctrl+C, Ctrl+X, Ctrl+V |
| Command palette | F1 |
| Spellbook | Ctrl+G |

The **spellbook** is the thing to remember. It shows all your current shortcuts and what the editor can do.

There is also a **leader key**, Ctrl+Space. Press it, let go, and a little box shows what you can press next (for example W to save or P for the command palette).

## Your own shortcuts

```sh
mgc --keymap
```

This opens `keymap.toml`, which comes with examples and a list of every command. Save it and it applies right away.

```toml
leader = "alt+space"

[keys]
"ctrl+k ctrl+s" = "file.save"   # one key after the other
"alt+j" = "cursor.down"
"ctrl+y" = "none"               # remove a shortcut
```

Your keys go on top of the normal ones. A mistake in one line gets reported and the rest still works. And you can't lock yourself in: if nothing is left to quit with, Ctrl+Q comes back.

## Good to know

- Saving is careful: it writes a temporary file first and swaps it in. Permissions, symlinks and Windows line endings stay as they are.
- There is no autosave or backup, and it won't notice if another program changes the file while you have it open.
- It only opens UTF-8 text files.
- **A shortcut does nothing?** Your terminal or desktop is probably grabbing it. Instead of F1 press Ctrl+Space then P, or change the keys in your keymap. Ctrl+Shift+P only works in terminals with the [kitty keyboard protocol](https://sw.kovidgoyal.net/kitty/keyboard-protocol/).
- **"Copied only inside MageCode"** means there is no desktop clipboard, for example over SSH.

## What's next

Syntax highlighting first, then a built-in terminal and a run script you can start with one key. Later tabs and search, downloadable language packages, and maybe an optional Vim-style mode.

## License

MageCode is free software under the [GNU General Public License](LICENSE), version 2 or (at your option) any later version. It comes without any warranty.

Copyright (C) 2026 Merlin2LmmL

The libraries it is built with have their own licenses, listed in [THIRD-PARTY-LICENSES.txt](THIRD-PARTY-LICENSES.txt).
