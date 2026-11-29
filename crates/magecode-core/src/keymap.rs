//! Keys, shortcuts and which command they run.

use std::fmt;

use anyhow::{Context, bail};
use toml::{Table, Value};

use crate::Command;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Code {
    Char(char),
    F(u8),
    Enter,
    Tab,
    Backspace,
    Delete,
    Insert,
    Escape,
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
    PageUp,
    PageDown,
}

/// Names used in the keymap file and on screen.
const NAMED: &[(Code, &str)] = &[
    (Code::Char(' '), "Space"),
    (Code::Enter, "Enter"),
    (Code::Tab, "Tab"),
    (Code::Backspace, "Backspace"),
    (Code::Delete, "Delete"),
    (Code::Insert, "Insert"),
    (Code::Escape, "Esc"),
    (Code::Left, "Left"),
    (Code::Right, "Right"),
    (Code::Up, "Up"),
    (Code::Down, "Down"),
    (Code::Home, "Home"),
    (Code::End, "End"),
    (Code::PageUp, "PageUp"),
    (Code::PageDown, "PageDown"),
];

/// One key press with its modifiers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Key {
    pub code: Code,
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
}

impl Key {
    /// Terminals report the same press in different ways, so every key goes
    /// through here to be comparable.
    pub fn new(code: Code, ctrl: bool, alt: bool, shift: bool) -> Key {
        let (code, shift) = match code {
            // In a shortcut, capitals only mean that shift was held.
            Code::Char(c) if ctrl || alt => (
                Code::Char(c.to_ascii_lowercase()),
                shift || c.is_ascii_uppercase(),
            ),
            // Typed on its own, the character already includes the shift.
            Code::Char(_) => (code, false),
            _ => (code, shift),
        };
        Key {
            code,
            ctrl,
            alt,
            shift,
        }
    }

    pub fn plain(code: Code) -> Key {
        Key::new(code, false, false, false)
    }

    pub fn ctrl(c: char) -> Key {
        Key::new(Code::Char(c), true, false, false)
    }

    pub fn parse(text: &str) -> anyhow::Result<Key> {
        // The key itself may be "+", as in "ctrl++".
        let (modifiers, name) = match text.strip_suffix("++") {
            Some(modifiers) => (modifiers, "+"),
            None if text == "+" => ("", "+"),
            None => text.rsplit_once('+').unwrap_or(("", text)),
        };
        let (mut ctrl, mut alt, mut shift) = (false, false, false);
        for modifier in modifiers.split('+').filter(|m| !m.is_empty()) {
            match modifier.to_ascii_lowercase().as_str() {
                "ctrl" => ctrl = true,
                "alt" => alt = true,
                "shift" => shift = true,
                _ => bail!("unknown modifier \"{modifier}\""),
            }
        }
        let code = parse_code(name).with_context(|| format!("unknown key \"{name}\""))?;
        if shift && !ctrl && !alt && matches!(code, Code::Char(_)) {
            bail!("write the shifted character itself instead of \"{text}\"");
        }
        Ok(Key::new(code, ctrl, alt, shift))
    }
}

fn parse_code(name: &str) -> Option<Code> {
    if let Some(&(code, _)) = NAMED.iter().find(|(_, n)| n.eq_ignore_ascii_case(name)) {
        return Some(code);
    }
    let mut chars = name.chars();
    match (chars.next()?, chars.as_str()) {
        (c, "") => Some(Code::Char(c)),
        ('f' | 'F', number) => number
            .parse()
            .ok()
            .filter(|n| (1..=24).contains(n))
            .map(Code::F),
        _ => None,
    }
}

impl fmt::Display for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (held, name) in [
            (self.ctrl, "Ctrl+"),
            (self.alt, "Alt+"),
            (self.shift, "Shift+"),
        ] {
            if held {
                f.write_str(name)?;
            }
        }
        if let Some((_, name)) = NAMED.iter().find(|(code, _)| *code == self.code) {
            return f.write_str(name);
        }
        match self.code {
            Code::Char(c) if self.ctrl || self.alt => write!(f, "{}", c.to_ascii_uppercase()),
            Code::Char(c) => write!(f, "{c}"),
            Code::F(n) => write!(f, "F{n}"),
            _ => unreachable!("every other key has a name"),
        }
    }
}

/// Parses keys pressed one after another, such as `ctrl+k ctrl+s`.
pub fn parse_sequence(text: &str, leader: Key) -> anyhow::Result<Vec<Key>> {
    let keys = text
        .split_whitespace()
        .map(|part| {
            if part.eq_ignore_ascii_case("<leader>") {
                Ok(leader)
            } else {
                Key::parse(part)
            }
        })
        .collect::<anyhow::Result<Vec<_>>>()?;
    if keys.is_empty() {
        bail!("empty shortcut");
    }
    Ok(keys)
}

#[derive(Debug, PartialEq)]
pub enum Lookup {
    Run(Command),
    /// More keys are needed.
    Prefix,
    Nothing,
}

#[derive(Clone)]
pub struct Keymap {
    pub leader: Key,
    /// In the order they were added. No sequence is the start of another.
    bindings: Vec<(Vec<Key>, Command)>,
}

const DEFAULT_BINDINGS: &[(&str, Command)] = &[
    ("ctrl+s", Command::Save),
    ("ctrl+q", Command::Quit),
    ("ctrl+z", Command::Undo),
    ("ctrl+y", Command::Redo),
    ("ctrl+a", Command::SelectAll),
    ("ctrl+c", Command::Copy),
    ("ctrl+x", Command::Cut),
    ("ctrl+v", Command::Paste),
    ("<leader> w", Command::Save),
    ("<leader> q", Command::Quit),
    ("<leader> u", Command::Undo),
    ("<leader> y", Command::Redo),
    ("<leader> a", Command::SelectAll),
    ("f1", Command::Palette),
    ("ctrl+shift+p", Command::Palette),
    ("<leader> p", Command::Palette),
    ("ctrl+g", Command::Spellbook),
    ("<leader> m", Command::Spellbook),
    ("enter", Command::Newline),
    ("tab", Command::Indent),
    ("backspace", Command::Backspace),
    ("delete", Command::Delete),
    ("left", Command::Left),
    ("right", Command::Right),
    ("up", Command::Up),
    ("down", Command::Down),
    ("home", Command::LineStart),
    ("end", Command::LineEnd),
    ("pageup", Command::PageUp),
    ("pagedown", Command::PageDown),
    ("shift+left", Command::SelectLeft),
    ("shift+right", Command::SelectRight),
    ("shift+up", Command::SelectUp),
    ("shift+down", Command::SelectDown),
    ("shift+home", Command::SelectLineStart),
    ("shift+end", Command::SelectLineEnd),
    ("shift+pageup", Command::SelectPageUp),
    ("shift+pagedown", Command::SelectPageDown),
];

impl Default for Keymap {
    fn default() -> Self {
        Keymap::with_defaults(default_leader())
    }
}

fn default_leader() -> Key {
    Key::ctrl(' ')
}

/// Whether pressing `key` is how one types a character.
fn types_text(key: Key) -> bool {
    matches!(key.code, Code::Char(_)) && !key.ctrl && !key.alt
}

fn parse_leader(value: &Value) -> anyhow::Result<Key> {
    let key = Key::parse(value.as_str().context("expected a key in quotes")?)?;
    if types_text(key) {
        bail!("a plain character would stop you from typing it");
    }
    Ok(key)
}

const TEMPLATE_INTRO: &str = r##"# MageCode keymap. Saving this file in MageCode applies it right away.
# Everything here is added on top of the default shortcuts.

# The key that "<leader>" stands for.
# leader = "ctrl+space"

[keys]
# "ctrl+k ctrl+s" = "file.save"   # two keys, one after the other
# "<leader> h" = "cursor.left"
# "alt+j" = "cursor.down"
# "ctrl+y" = "none"               # removes a shortcut

# Commands:
"##;

impl Keymap {
    pub fn empty() -> Keymap {
        Keymap {
            leader: default_leader(),
            bindings: Vec::new(),
        }
    }

    /// The defaults with a keymap file applied on top. Whatever is wrong with
    /// the file is described in the second value; everything else still counts.
    pub fn from_config(text: &str) -> (Keymap, Vec<String>) {
        let mut problems = Vec::new();
        let config: Table = match text.parse() {
            Ok(config) => config,
            Err(error) => {
                let error = error.to_string();
                let first_line = error.lines().next().unwrap_or("invalid file");
                return (Keymap::default(), vec![first_line.to_string()]);
            }
        };

        let mut leader = default_leader();
        if let Some(value) = config.get("leader") {
            match parse_leader(value) {
                Ok(key) => leader = key,
                Err(error) => problems.push(format!("leader: {error}")),
            }
        }

        let mut map = Keymap::with_defaults(leader);
        match config.get("keys") {
            Some(Value::Table(entries)) => {
                for (shortcut, value) in entries {
                    if let Err(error) = map.apply(shortcut, value) {
                        problems.push(format!("\"{shortcut}\": {error}"));
                    }
                }
            }
            Some(_) => problems.push("\"keys\" must be a [keys] section".to_string()),
            None => {}
        }
        for name in config.keys().filter(|k| *k != "leader" && *k != "keys") {
            problems.push(format!("unknown setting \"{name}\""));
        }

        if map.shortcuts(Command::Quit).is_empty() {
            map.bind(vec![Key::ctrl('q')], Command::Quit);
            problems.push("nothing was left to quit with, so Ctrl+Q still does".to_string());
        }
        (map, problems)
    }

    /// One line of the `[keys]` section.
    fn apply(&mut self, shortcut: &str, value: &Value) -> anyhow::Result<()> {
        let keys = parse_sequence(shortcut, self.leader)?;
        let name = value
            .as_str()
            .context("expected a command name in quotes")?;
        if name == "none" {
            self.unbind(&keys);
            return Ok(());
        }
        let command =
            Command::from_name(name).with_context(|| format!("unknown command \"{name}\""))?;
        if types_text(keys[0]) {
            bail!("starting with a plain character would stop you from typing it");
        }
        self.bind(keys, command);
        Ok(())
    }

    /// A keymap file that changes nothing and explains what can go into it.
    pub fn template() -> String {
        let mut text = String::from(TEMPLATE_INTRO);
        for command in Command::ALL {
            text.push_str(&format!("#   {:<22} {}\n", command.name(), command.title()));
        }
        text
    }

    fn with_defaults(leader: Key) -> Keymap {
        let mut map = Keymap {
            leader,
            bindings: Vec::new(),
        };
        for &(text, command) in DEFAULT_BINDINGS {
            let keys = parse_sequence(text, leader).expect("default shortcuts are valid");
            map.bind(keys, command);
        }
        map
    }

    /// Binds `keys`, replacing every binding they would be ambiguous with.
    pub fn bind(&mut self, keys: Vec<Key>, command: Command) {
        self.unbind(&keys);
        self.bindings.push((keys, command));
    }

    /// Removes `keys`, longer shortcuts starting with them and shorter ones
    /// they start with.
    pub fn unbind(&mut self, keys: &[Key]) {
        self.bindings
            .retain(|(bound, _)| !bound.starts_with(keys) && !keys.starts_with(bound));
    }

    pub fn lookup(&self, keys: &[Key]) -> Lookup {
        let mut result = Lookup::Nothing;
        for (bound, command) in &self.bindings {
            if bound == keys {
                return Lookup::Run(*command);
            }
            if bound.starts_with(keys) {
                result = Lookup::Prefix;
            }
        }
        result
    }

    /// The keys that can follow `prefix`, sorted, each with the command it runs
    /// or `None` if even more keys follow.
    pub fn next_keys(&self, prefix: &[Key]) -> Vec<(Key, Option<Command>)> {
        let mut next: Vec<_> = self
            .bindings
            .iter()
            .filter(|(bound, _)| bound.len() > prefix.len() && bound.starts_with(prefix))
            .map(|(bound, command)| {
                let ends = bound.len() == prefix.len() + 1;
                (bound[prefix.len()], ends.then_some(*command))
            })
            .collect();
        next.sort_by_key(|(key, _)| *key);
        next.dedup_by_key(|(key, _)| *key);
        next
    }

    /// Every shortcut for `command`, written out, oldest first.
    pub fn shortcuts(&self, command: Command) -> Vec<String> {
        self.bindings
            .iter()
            .filter(|(_, bound)| *bound == command)
            .map(|(keys, _)| {
                let keys: Vec<String> = keys.iter().map(Key::to_string).collect();
                keys.join(" ")
            })
            .collect()
    }

    /// The shortcut to show for `command`.
    pub fn shortcut(&self, command: Command) -> Option<String> {
        self.shortcuts(command).into_iter().next()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(text: &str) -> Vec<Key> {
        parse_sequence(text, Key::ctrl(' ')).unwrap()
    }

    #[test]
    fn parses_modifiers_and_named_keys() {
        assert_eq!(keys("ctrl+s"), [Key::ctrl('s')]);
        assert_eq!(
            keys("Ctrl+Shift+P"),
            [Key {
                code: Code::Char('p'),
                ctrl: true,
                alt: false,
                shift: true
            }]
        );
        assert_eq!(
            keys("shift+pageup f1"),
            [
                Key {
                    code: Code::PageUp,
                    ctrl: false,
                    alt: false,
                    shift: true
                },
                Key::plain(Code::F(1))
            ]
        );
        assert_eq!(keys("ctrl+space"), [Key::ctrl(' ')]);
        assert_eq!(keys("ctrl++"), [Key::ctrl('+')]);
    }

    #[test]
    fn leader_stands_for_the_leader_key() {
        assert_eq!(
            keys("<leader> w"),
            [Key::ctrl(' '), Key::plain(Code::Char('w'))]
        );
    }

    #[test]
    fn capitals_count_for_plain_letters() {
        assert_ne!(keys("g"), keys("G"));
    }

    #[test]
    fn rejects_nonsense() {
        for bad in ["", "ctrl+", "hyper+x", "ctrl+banana", "f99", "shift+a"] {
            assert!(parse_sequence(bad, Key::ctrl(' ')).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn keys_are_shown_the_way_people_write_them() {
        let shown: Vec<String> = keys("ctrl+shift+p ctrl+space w G f1 shift+left")
            .iter()
            .map(Key::to_string)
            .collect();
        assert_eq!(
            shown,
            ["Ctrl+Shift+P", "Ctrl+Space", "w", "G", "F1", "Shift+Left"]
        );
    }

    #[test]
    fn the_same_press_is_equal_however_the_terminal_reports_it() {
        let reported = Key::new(Code::Char('P'), true, false, false);
        assert_eq!(reported, keys("ctrl+shift+p")[0]);
        // For plain typing the character already says whether shift was held.
        let capital = Key::new(Code::Char('G'), false, false, true);
        assert_eq!(capital, keys("G")[0]);
    }

    #[test]
    fn defaults_cover_the_familiar_shortcuts() {
        let map = Keymap::default();
        for (text, command) in [
            ("ctrl+s", Command::Save),
            ("ctrl+q", Command::Quit),
            ("ctrl+z", Command::Undo),
            ("ctrl+y", Command::Redo),
            ("ctrl+c", Command::Copy),
            ("ctrl+x", Command::Cut),
            ("ctrl+v", Command::Paste),
            ("ctrl+a", Command::SelectAll),
            ("shift+left", Command::SelectLeft),
            ("enter", Command::Newline),
            ("<leader> w", Command::Save),
        ] {
            assert_eq!(map.lookup(&keys(text)), Lookup::Run(command), "{text}");
        }
    }

    #[test]
    fn the_start_of_a_chord_is_a_prefix() {
        let mut map = Keymap::default();
        map.bind(keys("ctrl+k ctrl+s"), Command::Save);
        assert_eq!(map.lookup(&keys("ctrl+k")), Lookup::Prefix);
        assert_eq!(map.lookup(&keys("ctrl+k ctrl+x")), Lookup::Nothing);
        assert_eq!(map.lookup(&keys("x")), Lookup::Nothing);
    }

    #[test]
    fn a_new_binding_replaces_whatever_it_overlaps() {
        let mut map = Keymap::default();
        // A single key takes over a former prefix, and the other way around.
        map.bind(keys("ctrl+space"), Command::Undo);
        assert_eq!(map.lookup(&keys("ctrl+space")), Lookup::Run(Command::Undo));
        map.bind(keys("ctrl+s ctrl+s"), Command::Quit);
        assert_eq!(map.lookup(&keys("ctrl+s")), Lookup::Prefix);
    }

    #[test]
    fn next_keys_lists_what_can_follow_a_prefix() {
        let mut map = Keymap::empty();
        map.bind(keys("ctrl+k s"), Command::Save);
        map.bind(keys("ctrl+k q q"), Command::Quit);
        map.bind(keys("ctrl+k q u"), Command::Undo);
        assert_eq!(
            map.next_keys(&keys("ctrl+k")),
            [(keys("q")[0], None), (keys("s")[0], Some(Command::Save))]
        );
    }

    #[test]
    fn shortcut_for_prefers_the_first_binding() {
        let map = Keymap::default();
        assert_eq!(map.shortcut(Command::Save).as_deref(), Some("Ctrl+S"));
        assert_eq!(Keymap::empty().shortcut(Command::Save), None);
    }

    #[test]
    fn a_config_file_adds_to_and_overrides_the_defaults() {
        let (map, problems) = Keymap::from_config(
            "[keys]\n\"ctrl+k ctrl+s\" = \"file.save\"\n\"ctrl+y\" = \"edit.undo\"\n\"ctrl+z\" = \"none\"\n",
        );
        assert_eq!(problems, Vec::<String>::new());
        assert_eq!(
            map.lookup(&keys("ctrl+k ctrl+s")),
            Lookup::Run(Command::Save)
        );
        assert_eq!(map.lookup(&keys("ctrl+y")), Lookup::Run(Command::Undo));
        assert_eq!(map.lookup(&keys("ctrl+z")), Lookup::Nothing);
        assert_eq!(map.lookup(&keys("ctrl+s")), Lookup::Run(Command::Save));
    }

    #[test]
    fn a_new_leader_moves_every_leader_shortcut() {
        let (map, problems) =
            Keymap::from_config("leader = \"ctrl+b\"\n[keys]\n\"<leader> z\" = \"edit.undo\"\n");
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(map.lookup(&keys("ctrl+b w")), Lookup::Run(Command::Save));
        assert_eq!(map.lookup(&keys("ctrl+b z")), Lookup::Run(Command::Undo));
        assert_eq!(map.lookup(&keys("ctrl+space")), Lookup::Nothing);
    }

    #[test]
    fn bad_entries_are_reported_and_the_rest_still_applies() {
        let (map, problems) = Keymap::from_config(
            "[keys]\n\"hyper+x\" = \"file.save\"\n\"f2\" = \"file.explode\"\n\"f3\" = 5\n\"f4\" = \"file.save\"\n",
        );
        assert_eq!(problems.len(), 3, "{problems:?}");
        assert!(problems[1].contains("file.explode"));
        assert_eq!(map.lookup(&keys("f4")), Lookup::Run(Command::Save));
    }

    #[test]
    fn shortcuts_that_would_stop_typing_are_refused() {
        let (map, problems) = Keymap::from_config(
            "leader = \"x\"\n[keys]\n\"j\" = \"cursor.down\"\n\"g g\" = \"cursor.up\"\n",
        );
        assert_eq!(problems.len(), 3, "{problems:?}");
        assert_eq!(map.lookup(&keys("j")), Lookup::Nothing);
        assert_eq!(map.leader, Key::ctrl(' '));
    }

    #[test]
    fn there_is_always_a_way_to_quit() {
        let (map, problems) =
            Keymap::from_config("[keys]\n\"ctrl+q\" = \"none\"\n\"<leader> q\" = \"none\"\n");
        assert_eq!(map.lookup(&keys("ctrl+q")), Lookup::Run(Command::Quit));
        assert_eq!(problems.len(), 1);
    }

    #[test]
    fn a_file_that_is_not_toml_leaves_the_defaults() {
        let (map, problems) = Keymap::from_config("[keys\n");
        assert_eq!(problems.len(), 1);
        assert_eq!(map.lookup(&keys("ctrl+s")), Lookup::Run(Command::Save));
    }

    #[test]
    fn the_template_is_valid_and_changes_nothing() {
        let template = Keymap::template();
        let (map, problems) = Keymap::from_config(&template);
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(map.bindings, Keymap::default().bindings);
        assert!(template.contains("select.page_down"));
    }

    #[test]
    fn every_command_name_is_unique_and_can_be_looked_up() {
        for &command in Command::ALL {
            assert_eq!(Command::from_name(command.name()), Some(command));
        }
    }
}
