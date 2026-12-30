//! The terminal, taken and given back: raw mode, the other screen, the mouse, pasting, and the colour behind everything.
use crossterm::event::{
    DisableBracketedPaste, DisableFocusChange, EnableBracketedPaste, EnableFocusChange, KeyboardEnhancementFlags,
    PopKeyboardEnhancementFlags, PushKeyboardEnhancementFlags,
};
use crossterm::style::Print;
use crossterm::terminal::{self, EnterAlternateScreen, LeaveAlternateScreen};
use crossterm::{cursor, execute};
use ratatui::Terminal;
use ratatui::backend::CrosstermBackend;
use ratatui::style::Color;
use std::io::{self, Stdout, stdout};

/// Clicks, dragging and the wheel, but not every move: crossterm's own mode asks for those too.
const MOUSE_ON: &str = "\x1b[?1000h\x1b[?1002h\x1b[?1006h";
const MOUSE_OFF: &str = "\x1b[?1006l\x1b[?1002l\x1b[?1000l";
/// The background of the terminal as the user has it.
const OWN_COLOR: &str = "\x1b]111\x07";

pub struct Screen {
    pub terminal: Terminal<CrosstermBackend<Stdout>>,
    /// The terminal tells ⇧⏎ from ⏎.
    keys: bool,
    painted: Option<Color>,
}

impl Screen {
    pub fn open() -> io::Result<Self> {
        terminal::enable_raw_mode()?;
        let keys = terminal::supports_keyboard_enhancement().unwrap_or(false);
        let mut screen = Self { terminal: Terminal::new(CrosstermBackend::new(stdout()))?, keys, painted: None };
        screen.take()?;
        // A failure must not leave the terminal unusable, nor its message on a screen that goes away.
        let before = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            let _ = release(keys);
            before(info);
        }));
        Ok(screen)
    }

    pub fn take(&mut self) -> io::Result<()> {
        terminal::enable_raw_mode()?;
        execute!(
            stdout(),
            EnterAlternateScreen,
            EnableBracketedPaste,
            EnableFocusChange,
            Print(MOUSE_ON),
            cursor::Hide
        )?;
        if self.keys {
            execute!(stdout(), PushKeyboardEnhancementFlags(KeyboardEnhancementFlags::DISAMBIGUATE_ESCAPE_CODES))?;
        }
        self.painted = None;
        self.terminal.clear()
    }

    pub fn release(&self) -> io::Result<()> {
        release(self.keys)
    }

    /// The colour of the theme also around the text, where the terminal has a margin.
    pub fn paint(&mut self, color: Color) -> io::Result<()> {
        if self.painted.replace(color) != Some(color)
            && let Color::Rgb(r, g, b) = color
        {
            execute!(stdout(), Print(format!("\x1b]11;#{r:02x}{g:02x}{b:02x}\x07")))?;
        }
        Ok(())
    }
}

fn release(keys: bool) -> io::Result<()> {
    if keys {
        execute!(stdout(), PopKeyboardEnhancementFlags)?;
    }
    execute!(
        stdout(),
        Print(MOUSE_OFF),
        DisableFocusChange,
        DisableBracketedPaste,
        Print(OWN_COLOR),
        LeaveAlternateScreen,
        cursor::Show
    )?;
    terminal::disable_raw_mode()
}

impl Drop for Screen {
    fn drop(&mut self) {
        let _ = self.release();
    }
}
