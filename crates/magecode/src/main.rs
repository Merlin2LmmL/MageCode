mod app;
mod clipboard;
mod input;
mod view;

use std::io::stdout;
use std::path::PathBuf;
use std::process::ExitCode;

use magecode_core::Buffer;
use ratatui::DefaultTerminal;
use ratatui::crossterm::event::{
    self, DisableBracketedPaste, EnableBracketedPaste, Event, KeyEventKind,
};
use ratatui::crossterm::execute;

use app::App;
use clipboard::SystemClipboard;

const USAGE: &str = "Usage: magecode <file>";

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

    // Open before taking over the terminal, so errors print normally.
    let opened = Buffer::open(&PathBuf::from(first)).and_then(|buffer| {
        let mut app = App::new(buffer);
        app.clipboard = Box::new(SystemClipboard::connect());
        edit(app)
    });
    match opened {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("magecode: {error:#}");
            ExitCode::FAILURE
        }
    }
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
