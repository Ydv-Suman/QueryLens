// Entry point — sets up terminal, runs the event loop, and guarantees cleanup on exit.

mod app;
mod screens;
mod widgets;

use std::io;
use crossterm::{
    event::{self, Event, KeyEventKind, PushKeyboardEnhancementFlags, PopKeyboardEnhancementFlags, KeyboardEnhancementFlags},
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
    execute,
};
use ratatui::prelude::*;
use app::App;

/// Terminal cleanup guard — restores terminal state even on panic.
struct CleanupGuard;

impl Drop for CleanupGuard {
    fn drop(&mut self) {
        let _ = execute!(io::stdout(), PopKeyboardEnhancementFlags);
        let _ = disable_raw_mode();
        let _ = execute!(io::stdout(), LeaveAlternateScreen);
    }
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    if let Some(arg) = std::env::args_os().nth(1) {
        if arg == "--version" || arg == "-V" {
            println!("querylens {}", env!("CARGO_PKG_VERSION"));
            return Ok(());
        }
        if arg == "--help" || arg == "-h" {
            println!("Usage: querylens [--version | --help]\nRun without arguments to open the database client.");
            return Ok(());
        }
        eprintln!("Unknown argument. Run querylens --help for usage.");
        std::process::exit(2);
    }

    enable_raw_mode()?;
    execute!(io::stdout(), EnterAlternateScreen)?;
    // Try to enable enhanced keyboard protocol for Ctrl+Enter support.
    // Falls back gracefully on terminals that don't support it.
    let _ = execute!(
        io::stdout(),
        PushKeyboardEnhancementFlags(KeyboardEnhancementFlags::DISAMBIGUATE_ESCAPE_CODES)
    );
    let _guard = CleanupGuard;

    let backend = CrosstermBackend::new(io::stdout());
    let mut terminal = Terminal::new(backend)?;

    // Use the same data directory as the Tauri desktop app so connections,
    // saved queries, and history are shared between both clients.
    let data_dir = dirs::data_dir()
        .unwrap_or_else(|| std::path::PathBuf::from("."))
        .join("com.sumanyadav.querylens");
    let mut app = App::new(data_dir).await;

    loop {
        terminal.draw(|frame| app.render(frame))?;

        if let Event::Key(key) = event::read()? {
            if key.kind != KeyEventKind::Press {
                continue;
            }
            if app.handle_key(key).await {
                break;
            }
        }
    }

    Ok(())
}
