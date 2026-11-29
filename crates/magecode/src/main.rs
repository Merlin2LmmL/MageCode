mod app;
mod clipboard;
mod config;
mod input;
mod popup;
mod view;
mod which_key;

use std::ffi::OsString;
use std::io::stdout;
use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::Context;
use magecode_core::{Buffer, Keymap};
use ratatui::DefaultTerminal;
use ratatui::crossterm::event::{
    self, DisableBracketedPaste, EnableBracketedPaste, Event, KeyEventKind,
};
use ratatui::crossterm::execute;

use app::App;
use clipboard::SystemClipboard;

const USAGE: &str = "Usage: magecode <file>
       magecode --keymap    edit your shortcuts";

fn main() -> ExitCode {
    let mut args = std::env::args_os().skip(1);
    let (Some(first), None) = (args.next(), args.next()) else {
        eprintln!("{USAGE}");
        return ExitCode::FAILURE;
    };
    if first == "-h" || first == "--help" {
        println!("{USAGE}");
        return ExitCode::SUCCESS;
    }

    match open(first).and_then(edit) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("magecode: {error:#}");
            ExitCode::FAILURE
        }
    }
}

/// Prepares the editor before it takes over the terminal, so that errors print
/// normally.
fn open(argument: OsString) -> anyhow::Result<App> {
    let keymap_file = config::keymap_file();
    let path = if argument == "--keymap" {
        let path = keymap_file
            .clone()
            .context("there is no config folder to put the keymap in")?;
        config::create_if_missing(&path, &Keymap::template())?;
        path
    } else {
        PathBuf::from(argument)
    };

    let mut app = App::new(Buffer::open(&path)?);
    app.clipboard = Box::new(SystemClipboard::connect());
    if let Some(keymap_file) = keymap_file {
        app.use_keymap_file(keymap_file);
    }
    Ok(app)
}

fn edit(app: App) -> anyhow::Result<()> {
    let mut terminal = ratatui::try_init()?;
    let result = execute!(stdout(), EnableBracketedPaste)
        .map_err(anyhow::Error::from)
        .and_then(|()| run(&mut terminal, app));
    let _ = execute!(stdout(), DisableBracketedPaste);
    ratatui::restore();
    result
}

fn run(terminal: &mut DefaultTerminal, mut app: App) -> anyhow::Result<()> {
    while !app.should_quit {
        terminal.draw(|frame| app.draw(frame))?;
        match event::read()? {
            Event::Key(key) if key.kind != KeyEventKind::Release => app.handle_key(key),
            Event::Paste(text) => app.paste(&text),
            // Anything else, such as a resize, only needs the redraw.
            _ => {}
        }
    }
    Ok(())
}
