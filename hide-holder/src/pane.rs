// Partly derived from Herdr v0.9.5 (https://github.com/herdrdev/herdr, commit
// 2ecf19a), src/pane/terminal.rs: the wheel's routing and
// `ghostty_recent_read_range`; and src/pane/input.rs: the key event a named
// key is encoded from (`ghostty_key_event_from_terminal_key`).
// Copyright 2025 herdr contributors. Licensed under the Apache License,
// Version 2.0; see NOTICE at the repository root.
// Changed by Hide: a wheel arrives as lines with an optional cell instead of
// a terminal event, a read is cut to the protocol's byte bound, and a key
// arrives by one of Hide's ten names instead of as a terminal event.

//! The pane's parsed terminal and everything read from it or written for
//! it: the program's output and the answers to its questions, the screen a
//! fragment draws, input that means something (PRD
//! engine-bundle-2-pane-holder D-8), the theme, its recent text (D-18), and
//! what its program says of itself for the pane's facts (PRD
//! engine-bundle-3-core-owns D-18, D-21). One lock holds it; nothing here
//! blocks.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use hide_holder_protocol::{
    Answer, Appearance, Key, MAX_READ_BYTES, MAX_READ_SCREEN_BYTES, Modifiers, Mouse, MouseAction,
    MouseButton, Scroll, Size, Theme, styled,
};
use hide_vt::{ActiveScreen, DefaultColor, RgbColor, Terminal};

use crate::answers::{self, Mark, Scanner};
use crate::osc::{OscState, parse_reported_cwd};
use crate::screen::{Capture, Defaults, Frame};

// A write the parser takes always fits the message that carries it.
const _: () = assert!(hide_vt::MAX_CLIPBOARD_BYTES == hide_holder_protocol::MAX_CLIPBOARD);

/// The parser's scrollback budget, libghostty's approximate bytes (PRD
/// engine-bundle-2-pane-holder D-17).
const SCROLLBACK_BYTES: usize = 2 * 1024 * 1024;

/// How long the screen waits on a program that turned synchronized output
/// on before it is drawn anyway, as Ghostty and kitty bound it: from the
/// last time it turned it on, so a program that begins each frame with it
/// is waited on per frame.
pub const SYNC_LIMIT: Duration = Duration::from_secs(1);

/// The pixel size, width and height, the holder gives a cell. It stands in
/// for the screen's, which the holder never knows and which differs per
/// screen that draws the pane: the cell and text-area pixel questions
/// (XTWINOPS 14t, 16t) are answered with it, and a program that asks for
/// pointer events in pixels (mode 1016) is told them in it, so the two
/// agree. Claude Code asks for pixels to hear a drag past the pane's edge.
pub const CELL_PIXELS: (u32, u32) = (10, 20);

/// What a wheel turned into.
pub enum Wheel {
    /// Bytes for the program: a mouse report or an arrow key.
    Input(Vec<u8>),
    /// The screen moved through its scrollback.
    Moved,
    /// Nothing changed.
    Still,
}

pub struct Pane {
    terminal: Terminal,
    capture: Capture,
    /// What libghostty answered while it parsed the last output.
    replies: Arc<Mutex<Vec<Vec<u8>>>>,
    scanner: Scanner,
    marks: Vec<(usize, Mark)>,
    defaults: Defaults,
    appearance: Appearance,
    /// The program chose its cursor's shape (DECSCUSR other than 0).
    shaped: bool,
    /// When the program last turned synchronized output on, while it is on.
    sync_since: Option<Instant>,
    /// The next capture reads every row: the colors or the size changed.
    everything: bool,
    /// Every byte of output the parser was fed, since the pane began.
    fed: u64,
    /// The title, progress and prompt marks the program sent.
    osc: OscState,
    /// The last whole folder the shell reported.
    cwd: Option<PathBuf>,
    /// The bells the program rang since the pane began.
    bells: u64,
    /// The text the program last wrote to the clipboard (OSC 52) and no
    /// connection has taken yet: only the latest, since each write replaces
    /// the clipboard.
    clipboard: Option<Vec<u8>>,
    /// The cell of the last pointer event reported in cells, so a motion
    /// that stays in it is not reported again, as Ghostty reports motion.
    reported_cell: Option<(u16, u16)>,
}

/// What the pane's facts are made from, read under the pane's lock.
#[derive(Debug)]
pub struct Observed {
    pub cwd: Option<String>,
    pub title: Option<String>,
    pub bells: u64,
    pub prompts: u64,
    pub bracketed_paste: bool,
    pub alternate_screen: bool,
    pub program_status: Option<hide_holder_protocol::ProgramStatus>,
    /// The screen's last rows as the screen rules read them: as many as it
    /// has rows, as an agent's screen is read; empty when not asked.
    pub screen: String,
    /// The title and progress the screen rules read.
    pub rules_title: String,
    pub progress: String,
}

impl Pane {
    /// A parser of `size` that answers color questions with `theme`, or
    /// with its own defaults where the theme, or any theme, is missing.
    pub fn new(size: Size, theme: Option<&Theme>) -> Result<Self, String> {
        let mut terminal = Terminal::new(size.cols, size.rows, SCROLLBACK_BYTES)
            .map_err(|error| format!("the terminal parser: {error}"))?;
        terminal
            .resize(size.cols, size.rows, CELL_PIXELS.0, CELL_PIXELS.1)
            .map_err(|error| format!("the terminal parser's cell size: {error}"))?;
        let replies = Arc::new(Mutex::new(Vec::new()));
        terminal
            .set_write_pty_callback({
                let replies = replies.clone();
                move |bytes: &[u8]| {
                    replies
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .push(bytes.to_vec());
                }
            })
            .map_err(|error| format!("the terminal parser's answers: {error}"))?;
        let mut capture =
            Capture::new().map_err(|error| format!("the terminal parser's screen: {error}"))?;
        let (initial_fg, initial_bg) = capture
            .colors(&terminal)
            .map_err(|error| format!("the terminal parser's colors: {error}"))?;
        let mut pane = Self {
            terminal,
            capture,
            replies,
            scanner: Scanner::default(),
            marks: Vec::new(),
            defaults: Defaults {
                initial_fg: Some(initial_fg),
                initial_bg: Some(initial_bg),
                ..Defaults::default()
            },
            appearance: Appearance::Unknown,
            shaped: false,
            sync_since: None,
            everything: true,
            fed: 0,
            osc: OscState::default(),
            cwd: None,
            bells: 0,
            clipboard: None,
            reported_cell: None,
        };
        let theme = theme.cloned().unwrap_or(Theme {
            foreground: None,
            background: None,
            cursor: None,
            palette: Vec::new(),
            appearance: Appearance::Unknown,
        });
        pane.theme(&theme, &mut Vec::new())
            .map_err(|error| format!("the terminal parser's theme: {error}"))?;
        Ok(pane)
    }

    /// Parses what the program wrote and answers what it asked, in the
    /// order it asked.
    pub fn feed(&mut self, bytes: &[u8], answers: &mut Vec<u8>) {
        self.feed_at(bytes, answers, Instant::now());
    }

    /// Every byte of output fed since the pane began.
    pub fn fed(&self) -> u64 {
        self.fed
    }

    fn feed_at(&mut self, bytes: &[u8], answers: &mut Vec<u8>, now: Instant) {
        self.fed += bytes.len() as u64;
        self.osc.observe(bytes);
        self.marks.clear();
        self.scanner.scan(bytes, &mut self.marks);
        let mut start = 0;
        for index in 0..self.marks.len() {
            let (end, mark) = self.marks[index];
            self.terminal.write(&bytes[start..end]);
            self.take_replies(answers);
            match mark {
                Mark::CursorShape(shape) => self.shaped = shape != 0,
                Mark::Reset => self.shaped = false,
                Mark::SyncStart => self.sync_since = Some(now),
            }
            start = end;
        }
        self.terminal.write(&bytes[start..]);
        self.take_replies(answers);
        self.take_reports();
        let synchronized = self
            .terminal
            .mode_get(hide_vt::MODE_SYNCHRONIZED_OUTPUT)
            .unwrap_or(false);
        self.sync_since = match (synchronized, self.sync_since) {
            (true, Some(since)) => Some(since),
            // Turned on in a way the scanner does not mark, such as with
            // other modes in one sequence.
            (true, None) => Some(now),
            (false, _) => None,
        };
    }

    /// Takes what the parser collected of the output: the bells and the
    /// last whole folder the shell reported (a relative one names no
    /// folder) for the facts, and the last clipboard write for the screen
    /// ([`Pane::take_clipboard`]).
    fn take_reports(&mut self) {
        self.bells = self
            .bells
            .saturating_add(u64::from(self.terminal.take_bell_count()));
        if let Some(cwd) = self
            .terminal
            .take_pwd_changes()
            .into_iter()
            .filter_map(|value| parse_reported_cwd(&value))
            .rfind(|path| path.is_absolute())
        {
            self.cwd = Some(cwd);
        }
        if let Some(copied) = self.terminal.take_clipboard_writes().pop() {
            self.clipboard = Some(copied);
        }
    }

    /// The text the program last wrote to the clipboard since this was last
    /// asked, once.
    pub fn take_clipboard(&mut self) -> Option<Vec<u8>> {
        self.clipboard.take()
    }

    /// What the pane's facts are made from now; the screen's text only when
    /// `screen` asks for it, since only screen rules read it.
    pub fn observe(&self, screen: bool) -> Result<Observed, hide_vt::Error> {
        let screen = if screen {
            self.recent_text(usize::from(self.terminal.rows()?))?.0
        } else {
            String::new()
        };
        Ok(Observed {
            cwd: self
                .cwd
                .as_ref()
                .map(|cwd| cwd.to_string_lossy().into_owned()),
            title: self.osc.title().map(str::to_owned),
            bells: self.bells,
            prompts: self.osc.prompts(),
            bracketed_paste: self.terminal.mode_get(hide_vt::MODE_BRACKETED_PASTE)?,
            alternate_screen: self.terminal.active_screen()? != ActiveScreen::Primary,
            program_status: self.osc.program_status().cloned(),
            screen,
            rules_title: self.osc.rules_title().to_owned(),
            progress: self.osc.progress().to_owned(),
        })
    }

    /// Drops the title and progress the screen rules read: the pane's agent
    /// changed.
    pub fn clear_retained(&mut self) {
        self.osc.clear_retained();
    }

    fn take_replies(&mut self, answers: &mut Vec<u8>) {
        let replies =
            std::mem::take(&mut *self.replies.lock().unwrap_or_else(PoisonError::into_inner));
        for reply in replies {
            if answers::keeps(&reply) {
                answers.extend_from_slice(&reply);
            }
        }
    }

    /// When the screen may be drawn: now, or once the program ends its
    /// synchronized output or [`SYNC_LIMIT`] passes.
    pub fn drawable_at(&self) -> Option<Instant> {
        self.sync_since.map(|since| since + SYNC_LIMIT)
    }

    /// Says nothing of which rows soft-wrap; see [`Capture::without_wraps`].
    #[cfg_attr(not(windows), allow(dead_code))] // only a Windows holder drops them
    pub fn without_wraps(&mut self) {
        self.capture.without_wraps();
    }

    /// The screen as it is now; `everything` reads every row again.
    pub fn take(&mut self, everything: bool) -> Result<Frame, hide_vt::Error> {
        let everything = everything || std::mem::take(&mut self.everything);
        self.capture
            .take(&self.terminal, &self.defaults, self.shaped, everything)
    }

    /// Resizes the parser, its cells [`CELL_PIXELS`] each; answers what it
    /// says of the new size (D-9).
    pub fn resize(&mut self, size: Size, answers: &mut Vec<u8>) -> Result<(), hide_vt::Error> {
        self.everything = true;
        let resized = self
            .terminal
            .resize(size.cols, size.rows, CELL_PIXELS.0, CELL_PIXELS.1);
        self.take_replies(answers);
        resized
    }

    /// Takes the node's theme: the colors questions are answered with until
    /// the program sets its own. Answers a change of appearance to a program
    /// that asked to be told (mode 2031).
    pub fn theme(&mut self, theme: &Theme, answers: &mut Vec<u8>) -> Result<(), hide_vt::Error> {
        let rgb = |color: Option<hide_holder_protocol::Rgb>| {
            color.map(|color| RgbColor {
                r: color.r,
                g: color.g,
                b: color.b,
            })
        };
        // A color the node did not give is answered with the parser's own
        // default, never left unanswered.
        self.terminal.set_default_color(
            DefaultColor::Foreground,
            rgb(theme.foreground).or(self.defaults.initial_fg),
        )?;
        self.terminal.set_default_color(
            DefaultColor::Background,
            rgb(theme.background).or(self.defaults.initial_bg),
        )?;
        self.terminal
            .set_default_color(DefaultColor::Cursor, rgb(theme.cursor))?;
        let mut palette = hide_vt::default_palette();
        for (index, color) in &theme.palette {
            palette[usize::from(*index)] = rgb(Some(*color)).unwrap_or_default();
        }
        self.terminal.set_default_palette(&palette)?;
        self.terminal.set_color_scheme(match theme.appearance {
            Appearance::Unknown => None,
            Appearance::Dark => Some(hide_vt::ColorScheme::Dark),
            Appearance::Light => Some(hide_vt::ColorScheme::Light),
        });
        self.defaults.theme_fg = rgb(theme.foreground);
        self.defaults.theme_bg = rgb(theme.background);
        self.everything = true;
        self.take_replies(answers);
        let changed = self.appearance != theme.appearance;
        self.appearance = theme.appearance;
        if changed && self.terminal.mode_get(hide_vt::MODE_COLOR_SCHEME_REPORT)? {
            match theme.appearance {
                Appearance::Dark => answers.extend_from_slice(b"\x1b[?997;1n"),
                Appearance::Light => answers.extend_from_slice(b"\x1b[?997;2n"),
                Appearance::Unknown => {}
            }
        }
        Ok(())
    }

    /// Pasted text for the program: wrapped only when it turned bracketed
    /// paste on.
    pub fn paste(&self, text: &[u8]) -> Result<Vec<u8>, hide_vt::Error> {
        let bracketed = self.terminal.mode_get(hide_vt::MODE_BRACKETED_PASTE)?;
        hide_vt::encode_paste(text, bracketed)
    }

    /// Named keys as the program asked to be told of them now: an arrow in
    /// application cursor mode, Escape under a keyboard protocol. Built as
    /// the terminal encodes a named key's event (derived from Herdr's
    /// `encode_terminal_key`), with macOS Option kept as Alt; none of these
    /// keys is a chord the legacy-shell table changes.
    pub fn keys(&self, keys: &[Key]) -> Result<Vec<u8>, hide_vt::Error> {
        use hide_vt::ffi;
        let mut encoder = hide_vt::KeyEncoder::new()?;
        encoder.set_from_terminal(&self.terminal);
        encoder.set_macos_option_as_alt(true);
        let mut bytes = Vec::new();
        for key in keys {
            let (code, mods, letter) = match key {
                Key::Escape => (ffi::GhosttyKey_GHOSTTY_KEY_ESCAPE, 0, None),
                Key::Enter => (hide_vt::KEY_ENTER, 0, None),
                Key::Tab => (ffi::GhosttyKey_GHOSTTY_KEY_TAB, 0, None),
                Key::ShiftTab => (ffi::GhosttyKey_GHOSTTY_KEY_TAB, hide_vt::MOD_SHIFT, None),
                Key::Up => (hide_vt::KEY_UP, 0, None),
                Key::Down => (hide_vt::KEY_DOWN, 0, None),
                Key::Left => (hide_vt::KEY_LEFT, 0, None),
                Key::Right => (hide_vt::KEY_RIGHT, 0, None),
                Key::Backspace => (ffi::GhosttyKey_GHOSTTY_KEY_BACKSPACE, 0, None),
                Key::CtrlC => (ffi::GhosttyKey_GHOSTTY_KEY_C, hide_vt::MOD_CTRL, Some('c')),
            };
            let mut event = hide_vt::KeyEvent::new()?;
            event.set_action(ffi::GhosttyKeyAction_GHOSTTY_KEY_ACTION_PRESS);
            event.set_key(code);
            event.set_mods(mods);
            if let Some(letter) = letter {
                event.set_unshifted_codepoint(u32::from(letter));
                event.set_utf8(letter.encode_utf8(&mut [0; 4]));
            }
            bytes.extend(encoder.encode(&event)?);
        }
        Ok(bytes)
    }

    /// A pointer event as the program asked to be told of it, or `None` when
    /// it tracks no mouse.
    pub fn mouse(&mut self, mouse: &Mouse) -> Result<Option<Vec<u8>>, hide_vt::Error> {
        let button = mouse.button.map(|button| match button {
            MouseButton::Left => hide_vt::MOUSE_BUTTON_LEFT,
            MouseButton::Middle => hide_vt::MOUSE_BUTTON_MIDDLE,
            MouseButton::Right => hide_vt::MOUSE_BUTTON_RIGHT,
        });
        let action = match mouse.action {
            MouseAction::Press => hide_vt::MOUSE_ACTION_PRESS,
            MouseAction::Release => hide_vt::MOUSE_ACTION_RELEASE,
            MouseAction::Motion => hide_vt::MOUSE_ACTION_MOTION,
        };
        self.report(
            action,
            button,
            (mouse.col, mouse.row),
            mouse.outside,
            mouse.modifiers,
        )
    }

    /// Encodes a pointer event at `cell`, or at `outside` when a held button
    /// dragged the pointer past the grid: in pixels for a program that asked
    /// for them (mode 1016), where a position past the edge is told as it is,
    /// negative or past the last pixel, as Ghostty tells a drag out of its
    /// surface; in cells otherwise, at the grid's cell nearest it.
    fn report(
        &mut self,
        action: hide_vt::ffi::GhosttyMouseAction,
        button: Option<hide_vt::ffi::GhosttyMouseButton>,
        (col, row): (u16, u16),
        outside: Option<(i32, i32)>,
        modifiers: Modifiers,
    ) -> Result<Option<Vec<u8>>, hide_vt::Error> {
        if !self.terminal.mouse_tracking_enabled()? {
            return Ok(None);
        }
        // ConPTY's input parser drops a pointer report with a coordinate
        // below zero, a release too, which would leave the program's button
        // held, so a Windows pane is told the grid's nearest cell
        // (docs/INSTALL.md, What each system supports).
        #[cfg(windows)]
        let outside: Option<(i32, i32)> = {
            let _ = outside;
            None
        };
        let cols = self.terminal.cols()?;
        let rows = self.terminal.rows()?;
        let cell = (
            col.min(cols.saturating_sub(1)),
            row.min(rows.saturating_sub(1)),
        );
        let pixels = self.terminal.mode_get(hide_vt::MODE_MOUSE_SGR_PIXELS)?;
        let motion = action == hide_vt::MOUSE_ACTION_MOTION;
        if !pixels && motion && self.reported_cell == Some(cell) {
            return Ok(None);
        }
        let mut encoder = hide_vt::MouseEncoder::new()?;
        encoder.set_from_terminal(&self.terminal);
        let mut event = hide_vt::MouseEvent::new()?;
        event.set_action(action);
        match button {
            Some(button) => event.set_button(button),
            None => event.clear_button(),
        }
        event.set_mods(mods(modifiers));
        if pixels {
            let (width, height) = CELL_PIXELS;
            encoder.set_size(
                u32::from(cols) * width,
                u32::from(rows) * height,
                width,
                height,
            );
            // Past the edge, a motion is reported only while a button is
            // held, as Ghostty reports a drag out of its surface.
            encoder.set_any_button_pressed(motion && button.is_some());
            // A cell past the edge is held to a grid's reach either side, so
            // its pixel always fits the report.
            let reach = i32::from(u16::MAX);
            let (x, y) = outside.map_or((i32::from(cell.0), i32::from(cell.1)), |(x, y)| {
                (x.clamp(-reach, reach), y.clamp(-reach, reach))
            });
            // The middle of the cell.
            event.set_position(
                (x as f32 + 0.5) * width as f32,
                (y as f32 + 0.5) * height as f32,
            );
        } else {
            encoder.set_size(u32::from(cols), u32::from(rows), 1, 1);
            event.set_position(f32::from(cell.0), f32::from(cell.1));
        }
        let bytes = encoder.encode(&event)?;
        if bytes.is_empty() {
            return Ok(None);
        }
        if !pixels {
            self.reported_cell = Some(cell);
        }
        Ok(Some(bytes))
    }

    /// A wheel: a report to a program that tracks the
    /// mouse, an arrow key on the alternate screen with mode 1007, or else
    /// the screen moves through its scrollback.
    pub fn scroll(&mut self, scroll: &Scroll) -> Result<Wheel, hide_vt::Error> {
        if scroll.lines == 0 {
            return Ok(Wheel::Still);
        }
        let up = scroll.lines > 0;
        if self.terminal.mouse_tracking_enabled()? {
            let button = if up {
                hide_vt::MOUSE_BUTTON_WHEEL_UP
            } else {
                hide_vt::MOUSE_BUTTON_WHEEL_DOWN
            };
            return Ok(
                match self.report(
                    hide_vt::MOUSE_ACTION_PRESS,
                    Some(button),
                    scroll.cell.unwrap_or((0, 0)),
                    None,
                    scroll.modifiers,
                )? {
                    Some(bytes) => Wheel::Input(bytes),
                    None => Wheel::Still,
                },
            );
        }
        if self.terminal.active_screen()? == ActiveScreen::Alternate
            && self
                .terminal
                .mode_get(hide_vt::MODE_MOUSE_ALTERNATE_SCROLL)?
        {
            let mut encoder = hide_vt::KeyEncoder::new()?;
            encoder.set_from_terminal(&self.terminal);
            let mut event = hide_vt::KeyEvent::new()?;
            event.set_action(hide_vt::ffi::GhosttyKeyAction_GHOSTTY_KEY_ACTION_PRESS);
            event.set_key(if up {
                hide_vt::KEY_UP
            } else {
                hide_vt::KEY_DOWN
            });
            let bytes = encoder.encode(&event)?;
            return Ok(if bytes.is_empty() {
                Wheel::Still
            } else {
                Wheel::Input(bytes)
            });
        }
        let before = self.terminal.scrollbar()?.offset;
        self.terminal
            .scroll_viewport_delta(-isize::from(scroll.lines));
        Ok(if self.terminal.scrollbar()?.offset == before {
            Wheel::Still
        } else {
            Wheel::Moved
        })
    }

    /// Puts the screen back at the bottom, as typing does; answers whether
    /// it moved.
    pub fn scroll_to_bottom(&mut self) -> bool {
        let Ok(before) = self.terminal.scrollbar() else {
            return false;
        };
        if before.offset + before.len >= before.total {
            return false;
        }
        self.terminal.scroll_viewport_bottom();
        true
    }

    /// Where the screen is in its scrollback, in rows above the bottom
    /// (the scroll metrics a client reads).
    pub fn scroll_position(&self) -> Result<Answer, hide_vt::Error> {
        let (offset_from_bottom, max_offset_from_bottom) = self.position()?;
        Ok(Answer::Scroll {
            offset_from_bottom,
            max_offset_from_bottom,
        })
    }

    /// Moves the screen to `offset_from_bottom` rows above the bottom, past
    /// the top clamped to it; answers where it is
    /// then and whether it moved.
    pub fn scroll_to(&mut self, offset_from_bottom: u64) -> Result<(Answer, bool), hide_vt::Error> {
        let (before, max) = self.position()?;
        let target = offset_from_bottom.min(max);
        if target == 0 {
            self.terminal.scroll_viewport_bottom();
        } else {
            // Both fit an isize: the scrollback is bounded by its bytes.
            self.terminal
                .scroll_viewport_delta(before as isize - target as isize);
        }
        let moved = self.position()?.0 != before;
        Ok((self.scroll_position()?, moved))
    }

    /// The screen's rows above the bottom of its scrollback, and the most
    /// it can be.
    fn position(&self) -> Result<(u64, u64), hide_vt::Error> {
        let bar = self.terminal.scrollbar()?;
        let max = bar.total.saturating_sub(bar.len);
        Ok((max.saturating_sub(bar.offset) as u64, max as u64))
    }

    /// The last `lines` rows as text with soft wraps joined (the
    /// unwrapped read), cut from the oldest side to [`MAX_READ_BYTES`]. The
    /// screen's scroll position is not touched: rows are read by their place
    /// in the whole screen.
    pub fn read(&self, lines: u16) -> Result<Answer, hide_vt::Error> {
        let (text, truncated) = self.recent_text(usize::from(lines))?;
        Ok(Answer::Text { text, truncated })
    }

    /// The ordinary read and the active screen from the same terminal
    /// state. The holder owns the pane lock across this call. A scrolled
    /// viewport shows old output and does not move the active screen.
    pub fn read_with_screen(&self, lines: u16) -> Result<Answer, hide_vt::Error> {
        let (text, truncated) = self.recent_text(usize::from(lines))?;
        let screen = self
            .active_ansi()
            .ok()
            .filter(|screen| screen.len() <= MAX_READ_SCREEN_BYTES);
        Ok(Answer::ReadWithScreen {
            text,
            truncated,
            screen,
        })
    }

    fn active_ansi(&self) -> Result<String, hide_vt::Error> {
        let total = self.terminal.total_rows()?;
        let rows = usize::from(self.terminal.rows()?);
        let cols = self.terminal.cols()?;
        if total == 0 || rows == 0 || cols == 0 {
            return Ok(String::new());
        }
        self.terminal.read_ansi_screen(
            (0, total.saturating_sub(rows) as u32),
            (cols - 1, (total - 1) as u32),
            false,
            false,
        )
    }

    /// The rows the screen shows now, wherever the screen connection
    /// scrolled it, as text with soft wraps joined,
    /// cut as a read is. The scroll position is not touched.
    pub fn read_visible(&self) -> Result<Answer, hide_vt::Error> {
        let rows = self.terminal.rows()?;
        let cols = self.terminal.cols()?;
        if rows == 0 || cols == 0 {
            return Ok(Answer::Text {
                text: String::new(),
                truncated: false,
            });
        }
        let text =
            self.terminal
                .read_text_viewport((0, 0), (cols - 1, u32::from(rows - 1)), false)?;
        Ok(styled(text, false))
    }

    /// The rows the screen shows now, wherever the screen connection
    /// scrolled it, with their styling as escape sequences, cut as a read is.
    /// The scroll position is not touched.
    pub fn read_screen(&self) -> Result<Answer, hide_vt::Error> {
        let rows = self.terminal.rows()?;
        let cols = self.terminal.cols()?;
        if rows == 0 || cols == 0 {
            return Ok(styled(String::new(), false));
        }
        let text =
            self.terminal
                .read_ansi_viewport((0, 0), (cols - 1, u32::from(rows - 1)), false)?;
        Ok(styled(text, false))
    }

    /// The rows [`Pane::read`] reads with soft wraps joined, so a reader
    /// narrower than the pane wraps each line at its own width, with their
    /// styling as escape sequences, cut to [`MAX_READ_BYTES`] by
    /// [`newest_rows`]. The first line may be the end of one that began
    /// above the rows read.
    pub fn read_rows(&self, lines: u16) -> Result<Answer, hide_vt::Error> {
        let cols = self.terminal.cols()?;
        let Some((start, end)) = self.recent_range(usize::from(lines))? else {
            return Ok(styled(String::new(), false));
        };
        let text = self.terminal.read_ansi_screen(
            (0, start as u32),
            (cols.saturating_sub(1), end as u32),
            false,
            true,
        )?;
        Ok(newest_rows(text, start > 0))
    }

    /// [`Pane::read`]'s text, and whether rows were left out.
    fn recent_text(&self, lines: usize) -> Result<(String, bool), hide_vt::Error> {
        let cols = self.terminal.cols()?;
        let Some((start, end)) = self.recent_range(lines)? else {
            return Ok((String::new(), false));
        };
        let mut text = self.terminal.read_text_screen(
            (0, start as u32),
            (cols.saturating_sub(1), end as u32),
            false,
        )?;
        // Rows before the range were left out; blank rows after the last
        // with text are not text.
        let mut truncated = start > 0;
        if text.len() > MAX_READ_BYTES {
            let mut cut = text.len() - MAX_READ_BYTES;
            while !text.is_char_boundary(cut) {
                cut += 1;
            }
            text.drain(..cut);
            truncated = true;
        }
        Ok((text, truncated))
    }

    /// Derived from Herdr's `ghostty_recent_read_range`: on the alternate screen its last
    /// rows; on the primary one, rows up to the last that has text or the
    /// cursor's, whichever is lower.
    fn recent_range(&self, lines: usize) -> Result<Option<(usize, usize)>, hide_vt::Error> {
        let terminal = &self.terminal;
        let total = terminal.total_rows()?;
        let cols = terminal.cols()?;
        if total == 0 || cols == 0 || lines == 0 {
            return Ok(None);
        }
        let last = total - 1;
        if terminal.active_screen()? != ActiveScreen::Primary {
            return Ok(Some(((last + 1).saturating_sub(lines), last)));
        }
        let rows = usize::from(terminal.rows()?);
        let viewport_start = total.saturating_sub(rows);
        let cursor_row = (viewport_start + usize::from(terminal.cursor_y()?)).min(last);
        let mut content = None;
        for row in (viewport_start..total).rev() {
            let mut blank = true;
            terminal.for_each_screen_row_cell(row as u32, |_, graphemes| {
                if graphemes
                    .iter()
                    .any(|code| char::from_u32(*code).is_some_and(|ch| !ch.is_whitespace()))
                {
                    blank = false;
                }
            })?;
            if !blank {
                content = Some(row);
                break;
            }
        }
        let end = content.map_or(last, |row| row.max(cursor_row));
        Ok(Some(((end + 1).saturating_sub(lines), end)))
    }
}

/// A styled read of the screen cut to [`MAX_READ_BYTES`] from the oldest
/// side, at a row's start, so no escape sequence is cut in two.
fn styled(mut text: String, mut truncated: bool) -> Answer {
    if text.len() > MAX_READ_BYTES {
        let cut = text.len() - MAX_READ_BYTES;
        let cut = text[cut..]
            .find('\n')
            .map_or(text.len(), |newline| cut + newline + 1);
        text.drain(..cut);
        truncated = true;
    }
    Answer::Text { text, truncated }
}

/// The last rows' styled read cut to [`MAX_READ_BYTES`] from the oldest side
/// ([`styled::newest_bytes`]): its lines are joined, so one may be longer
/// than the bound and a cut at a line's start could leave nothing; this one
/// keeps the newest bytes, from a character or a whole sequence, with the
/// style in effect there opened again, and at least `MAX_READ_BYTES -
/// CUT_SLACK` of them, so a reader whose own bound is smaller always cuts
/// too.
fn newest_rows(text: String, truncated: bool) -> Answer {
    // A read within the bound, every poll's usual case, is handed on as it
    // is: no walk over it and no copy.
    if text.len() <= MAX_READ_BYTES {
        return Answer::Text { text, truncated };
    }
    let (text, _) = styled::newest_bytes(&text, MAX_READ_BYTES, &str::len);
    Answer::Text {
        text,
        truncated: true,
    }
}

fn mods(modifiers: Modifiers) -> u16 {
    let mut mods = 0;
    for (bit, ghostty) in [
        (Modifiers::SHIFT, hide_vt::MOD_SHIFT),
        (Modifiers::CTRL, hide_vt::MOD_CTRL),
        (Modifiers::ALT, hide_vt::MOD_ALT),
        (Modifiers::SUPER, hide_vt::MOD_SUPER),
    ] {
        if modifiers.0 & bit != 0 {
            mods |= ghostty;
        }
    }
    mods
}

#[cfg(test)]
mod tests {
    use hide_holder_protocol::Rgb;

    use super::*;

    fn pane() -> Pane {
        Pane::new(Size { rows: 24, cols: 80 }, None).unwrap()
    }

    fn answers(pane: &mut Pane, chunks: &[&[u8]]) -> String {
        let mut answers = Vec::new();
        for chunk in chunks {
            pane.feed(chunk, &mut answers);
        }
        String::from_utf8(answers).unwrap()
    }

    fn theme(pane: &mut Pane, appearance: Appearance) -> String {
        let mut answers = Vec::new();
        pane.theme(
            &Theme {
                foreground: Some(Rgb {
                    r: 0x10,
                    g: 0x20,
                    b: 0x30,
                }),
                background: Some(Rgb { r: 1, g: 2, b: 3 }),
                cursor: None,
                palette: vec![(1, Rgb { r: 9, g: 9, b: 9 })],
                appearance,
            },
            &mut answers,
        )
        .unwrap();
        String::from_utf8(answers).unwrap()
    }

    #[test]
    fn a_named_key_is_typed_as_the_program_asked_for_keys_now() {
        let mut pane = pane();
        let every = [
            Key::Escape,
            Key::Enter,
            Key::Tab,
            Key::ShiftTab,
            Key::Up,
            Key::Down,
            Key::Left,
            Key::Right,
            Key::Backspace,
            Key::CtrlC,
        ];
        assert_eq!(
            pane.keys(&every).unwrap(),
            b"\x1b\r\t\x1b[Z\x1b[A\x1b[B\x1b[D\x1b[C\x7f\x03"
        );
        // Application cursor keys, then a keyboard protocol that reports
        // Escape and Ctrl+C unambiguously.
        answers(&mut pane, &[b"\x1b[?1h"]);
        assert_eq!(pane.keys(&[Key::Up, Key::Enter]).unwrap(), b"\x1bOA\r");
        answers(&mut pane, &[b"\x1b[>1u"]);
        assert_eq!(
            pane.keys(&[Key::Escape, Key::CtrlC]).unwrap(),
            b"\x1b[27u\x1b[99;5u"
        );
    }

    #[test]
    fn each_question_is_answered_once_in_the_order_asked() {
        let mut pane = pane();
        let asked = answers(
            &mut pane,
            &[
                b"\x1b[6n\x1b[c\x1b[>c\x1b[=c\x1b[18t\x1b[14t\x1b[16t\x1b]10;?\x07\x1b]4;1;?\x07\
                \x1bP+q544E;4D73;5463;536574756C63;66756C6C6B6264\x1b\\\x1b[>q\x1b[?2004$p\x05",
            ],
        );
        assert_eq!(
            asked,
            "\x1b[1;1R\x1b[?62;22c\x1b[>1;0;0c\x1bP!|00000000\x1b\\\x1b[8;24;80t\x1b[4;480;800t\x1b[6;20;10t\
             \x1b]10;rgb:ffff/ffff/ffff\x07\x1b]4;1;rgb:cccc/6666/6666\x07\x1bP1+r544E=787465726D2D323536636F6C6F72\x1b\\\
             \x1bP1+r5463\x1b\\\x1bP>|libghostty\x1b\\\x1b[?2004;2$y"
        );
    }

    #[test]
    fn a_question_split_across_reads_is_answered_once() {
        let mut pane = pane();
        assert_eq!(
            answers(&mut pane, &[b"\x1b[", b"6n\x1b[1", b"8", b"t"]),
            "\x1b[1;1R\x1b[8;24;80t"
        );
    }

    #[test]
    fn pixel_questions_are_answered_with_the_stand_in_cell_size() {
        let mut pane = pane();
        // 80 by 24 cells of 10 by 20 pixels; a size report (mode 2048)
        // stays unsent.
        assert_eq!(
            answers(&mut pane, &[b"\x1b[14t\x1b[16t\x1b[?2048h"]),
            "\x1b[4;480;800t\x1b[6;20;10t"
        );
        let mut resized = Vec::new();
        pane.resize(
            Size {
                rows: 30,
                cols: 100,
            },
            &mut resized,
        )
        .unwrap();
        assert!(resized.is_empty(), "{resized:?}");
        assert_eq!(
            answers(&mut pane, &[b"\x1b[18t\x1b[14t"]),
            "\x1b[8;30;100t\x1b[4;600;1000t"
        );
    }

    #[test]
    fn a_theme_answers_colors_until_the_program_sets_its_own_and_after_it_resets_them() {
        let mut pane = pane();
        // No theme yet: the parser's own defaults answer, so a program
        // never waits for an answer that does not come.
        assert_eq!(
            answers(&mut pane, &[b"\x1b]10;?\x07\x1b]11;?\x07"]),
            "\x1b]10;rgb:ffff/ffff/ffff\x07\x1b]11;rgb:0000/0000/0000\x07"
        );
        theme(&mut pane, Appearance::Dark);
        let asked = b"\x1b]10;?\x07\x1b]11;?\x1b\\\x1b]4;1;?\x07";
        let themed = "\x1b]10;rgb:1010/2020/3030\x07\x1b]11;rgb:0101/0202/0303\x1b\\\
                      \x1b]4;1;rgb:0909/0909/0909\x07";
        assert_eq!(answers(&mut pane, &[asked]), themed);
        answers(&mut pane, &[b"\x1b]10;#abcdef\x07\x1b]4;1;#123456\x07"]);
        let own = "\x1b]10;rgb:abab/cdcd/efef\x07\x1b]11;rgb:0101/0202/0303\x1b\\\
                   \x1b]4;1;rgb:1212/3434/5656\x07";
        assert_eq!(answers(&mut pane, &[asked]), own);
        // A theme that changes later does not override the program's own.
        theme(&mut pane, Appearance::Dark);
        assert_eq!(answers(&mut pane, &[asked]), own);
        answers(&mut pane, &[b"\x1b]110\x07\x1b]104;1\x07"]);
        assert_eq!(answers(&mut pane, &[asked]), themed);
    }

    #[test]
    fn a_theme_given_at_the_start_answers_the_first_question() {
        let theme = Theme {
            foreground: None,
            background: Some(Rgb { r: 1, g: 2, b: 3 }),
            cursor: None,
            palette: Vec::new(),
            appearance: Appearance::Light,
        };
        let mut pane = Pane::new(Size { rows: 24, cols: 80 }, Some(&theme)).unwrap();
        assert_eq!(
            answers(&mut pane, &[b"\x1b]10;?\x07\x1b]11;?\x07\x1b[?996n"]),
            "\x1b]10;rgb:ffff/ffff/ffff\x07\x1b]11;rgb:0101/0202/0303\x07\x1b[?997;2n"
        );
    }

    #[test]
    fn synchronized_output_is_waited_on_from_each_start_up_to_its_bound() {
        let mut pane = pane();
        let start = Instant::now();
        pane.feed_at(b"\x1b[?2026hframe one", &mut Vec::new(), start);
        assert_eq!(pane.drawable_at(), Some(start + SYNC_LIMIT));
        // A program that begins its next frame before ending the last is
        // waited on from that frame's start, as Ghostty and kitty do.
        let later = start + Duration::from_millis(700);
        pane.feed_at(b"\x1b[?2026hframe two", &mut Vec::new(), later);
        assert_eq!(pane.drawable_at(), Some(later + SYNC_LIMIT));
        pane.feed_at(b"more", &mut Vec::new(), later + Duration::from_millis(500));
        assert_eq!(pane.drawable_at(), Some(later + SYNC_LIMIT));
        pane.feed_at(b"\x1b[?2026l", &mut Vec::new(), later);
        assert_eq!(pane.drawable_at(), None);
    }

    #[test]
    fn an_appearance_change_is_told_only_to_a_program_that_asked() {
        let mut pane = pane();
        assert_eq!(theme(&mut pane, Appearance::Dark), "");
        assert_eq!(answers(&mut pane, &[b"\x1b[?996n"]), "\x1b[?997;1n");
        answers(&mut pane, &[b"\x1b[?2031h"]);
        assert_eq!(theme(&mut pane, Appearance::Light), "\x1b[?997;2n");
        assert_eq!(theme(&mut pane, Appearance::Light), "");
    }

    #[test]
    fn a_paste_is_wrapped_only_in_bracketed_paste_mode() {
        let mut pane = pane();
        assert_eq!(pane.paste(b"a\nb\x1bc").unwrap(), b"a\rb c");
        answers(&mut pane, &[b"\x1b[?2004h"]);
        assert_eq!(
            pane.paste(b"a\nb\x1bc").unwrap(),
            b"\x1b[200~a\nb c\x1b[201~"
        );
    }

    /// A screen sends a paste's line breaks as carriage returns, as a
    /// terminal does (with-hide/hide issue 2952): inside bracketed paste they stay
    /// carriage returns, so the program reads the lines as one paste.
    #[test]
    fn a_pasted_carriage_return_stays_one_inside_bracketed_paste() {
        let mut pane = pane();
        assert_eq!(pane.paste(b"a\rb").unwrap(), b"a\rb");
        answers(&mut pane, &[b"\x1b[?2004h"]);
        assert_eq!(pane.paste(b"a\rb").unwrap(), b"\x1b[200~a\rb\x1b[201~");
    }

    fn press(col: u16, row: u16) -> Mouse {
        Mouse {
            action: MouseAction::Press,
            button: Some(MouseButton::Left),
            col,
            row,
            modifiers: Modifiers::default(),
            outside: None,
        }
    }

    fn drag(col: u16, row: u16, outside: Option<(i32, i32)>) -> Mouse {
        Mouse {
            action: MouseAction::Motion,
            outside,
            ..press(col, row)
        }
    }

    fn wheel(lines: i16) -> Scroll {
        Scroll {
            lines,
            cell: Some((1, 2)),
            modifiers: Modifiers::default(),
        }
    }

    #[test]
    fn a_mouse_event_follows_the_programs_mouse_mode_or_is_dropped() {
        let mut pane = pane();
        assert_eq!(pane.mouse(&press(3, 4)).unwrap(), None);
        answers(&mut pane, &[b"\x1b[?1000h\x1b[?1006h"]);
        assert_eq!(
            pane.mouse(&press(3, 4)).unwrap().as_deref(),
            Some(&b"\x1b[<0;4;5M"[..])
        );
    }

    #[test]
    fn a_program_that_asks_for_pixels_hears_a_drag_past_the_edge_in_pixels() {
        let mut pane = pane();
        answers(&mut pane, &[b"\x1b[?1002h\x1b[?1006h\x1b[?1016h"]);
        let said = |pane: &mut Pane, mouse: &Mouse| {
            String::from_utf8(pane.mouse(mouse).unwrap().unwrap()).unwrap()
        };
        // A cell is 10 by 20 pixels, told at its middle; past the edge on
        // Windows, at the grid's nearest cell, since ConPTY drops the rest.
        assert_eq!(said(&mut pane, &press(3, 4)), "\x1b[<0;35;90M");
        let (above, further, below) = if cfg!(windows) {
            ("\x1b[<32;45;10M", "\x1b[<32;45;10M", "\x1b[<32;795;470M")
        } else {
            ("\x1b[<32;45;-50M", "\x1b[<32;45;-70M", "\x1b[<32;855;610M")
        };
        assert_eq!(said(&mut pane, &drag(4, 0, Some((4, -3)))), above);
        assert_eq!(said(&mut pane, &drag(4, 0, Some((4, -4)))), further);
        assert_eq!(said(&mut pane, &drag(79, 23, Some((85, 30)))), below);
        let release = Mouse {
            action: MouseAction::Release,
            ..press(5, 6)
        };
        assert_eq!(said(&mut pane, &release), "\x1b[<0;55;130m");
    }

    #[test]
    fn a_drag_past_the_edge_is_told_in_cells_once_at_the_nearest_cell() {
        let mut pane = pane();
        answers(&mut pane, &[b"\x1b[?1002h\x1b[?1006h"]);
        assert!(pane.mouse(&press(4, 1)).unwrap().is_some());
        assert_eq!(
            pane.mouse(&drag(4, 0, Some((4, -1)))).unwrap().as_deref(),
            Some(&b"\x1b[<32;5;1M"[..])
        );
        assert_eq!(pane.mouse(&drag(4, 0, Some((4, -2)))).unwrap(), None);
        assert_eq!(
            pane.mouse(&drag(4, 1, None)).unwrap().as_deref(),
            Some(&b"\x1b[<32;5;2M"[..])
        );
    }

    fn wheel_input(pane: &mut Pane, lines: i16) -> Option<Vec<u8>> {
        match pane.scroll(&wheel(lines)).unwrap() {
            Wheel::Input(bytes) => Some(bytes),
            Wheel::Moved | Wheel::Still => None,
        }
    }

    #[test]
    fn a_wheel_is_routed_as_herdr_routes_it() {
        let mut pane = pane();
        answers(&mut pane, &[b"\x1b[?1000h\x1b[?1006h"]);
        assert_eq!(
            wheel_input(&mut pane, 3).as_deref(),
            Some(&b"\x1b[<64;2;3M"[..])
        );
        answers(&mut pane, &[b"\x1b[?1000l\x1b[?1049h\x1b[?1007h"]);
        assert_eq!(wheel_input(&mut pane, 1).as_deref(), Some(&b"\x1b[A"[..]));
        assert_eq!(wheel_input(&mut pane, -1).as_deref(), Some(&b"\x1b[B"[..]));
        answers(&mut pane, &[b"\x1b[?1h"]);
        assert_eq!(wheel_input(&mut pane, 1).as_deref(), Some(&b"\x1bOA"[..]));
        answers(&mut pane, &[b"\x1b[?1049l"]);
        assert!(matches!(pane.scroll(&wheel(3)).unwrap(), Wheel::Still));
        let lines: String = (0..60).map(|row| format!("row {row}\r\n")).collect();
        answers(&mut pane, &[lines.as_bytes()]);
        assert!(matches!(pane.scroll(&wheel(3)).unwrap(), Wheel::Moved));
        assert!(pane.scroll_to_bottom());
        assert!(!pane.scroll_to_bottom());
    }

    fn at(offset_from_bottom: u64, max_offset_from_bottom: u64) -> Answer {
        Answer::Scroll {
            offset_from_bottom,
            max_offset_from_bottom,
        }
    }

    #[test]
    fn the_scroll_position_counts_rows_above_the_bottom_and_a_scroll_to_moves_what_the_screen_shows()
     {
        let mut pane = pane();
        assert_eq!(pane.scroll_position().unwrap(), at(0, 0));
        // 60 rows and the cursor's on a screen of 24: 37 rows above it.
        let lines: String = (0..60).map(|row| format!("row {row}\r\n")).collect();
        answers(&mut pane, &[lines.as_bytes()]);
        assert_eq!(pane.scroll_position().unwrap(), at(0, 37));
        pane.scroll(&wheel(3)).unwrap();
        assert_eq!(pane.scroll_position().unwrap(), at(3, 37));
        assert_eq!(pane.scroll_to(10).unwrap(), (at(10, 37), true));
        // The screen shows rows 27 to 50 now.
        let Answer::Text { text, .. } = pane.read_visible().unwrap() else {
            panic!("a visible read answers text");
        };
        assert!(
            text.starts_with("row 27\n") && text.contains("row 50"),
            "{text}"
        );
        assert!(!text.contains("row 51"), "{text}");
        assert_eq!(pane.scroll_to(10).unwrap(), (at(10, 37), false));
        assert_eq!(pane.scroll_to(u64::MAX).unwrap(), (at(37, 37), true));
        assert_eq!(pane.scroll_to(0).unwrap(), (at(0, 37), true));
    }

    #[test]
    fn a_read_gives_the_recent_rows_joined_and_says_when_rows_were_left_out() {
        let mut pane = pane();
        let lines: String = (0..30).map(|row| format!("row {row}\r\n")).collect();
        answers(
            &mut pane,
            &[lines.as_bytes(), b"a long line ", &[b'x'; 100]],
        );
        let Answer::Text { text, truncated } = pane.read(3).unwrap() else {
            panic!("not a text");
        };
        assert!(truncated);
        // Rows, not lines: the long line takes the last two.
        assert_eq!(text, format!("row 29\na long line {}", "x".repeat(100)));
        let Answer::Text { text, truncated } = pane.read(2000).unwrap() else {
            panic!("not a text");
        };
        assert!(!truncated, "{text}");
        assert!(text.starts_with("row 0\n"), "{text}");
        // Every row with text, and blank rows after it on the screen.
        let mut short = Pane::new(Size { rows: 24, cols: 80 }, None).unwrap();
        answers(&mut short, &[b"one\r\ntwo"]);
        let Answer::Text { text, truncated } = short.read(2).unwrap() else {
            panic!("not a text");
        };
        assert_eq!((text.as_str(), truncated), ("one\ntwo", false));
        let Answer::Text { text, truncated } = short.read(1).unwrap() else {
            panic!("not a text");
        };
        assert_eq!((text.as_str(), truncated), ("two", true));
    }

    #[test]
    fn a_styled_read_of_the_last_rows_joins_soft_wraps_and_keeps_the_color() {
        let mut pane = Pane::new(Size { rows: 6, cols: 20 }, None).unwrap();
        // 50 colored characters fold over three 20-column rows; the short
        // line after it ended with a line break of its own.
        let long = format!("{}{}", "a".repeat(25), "b".repeat(25));
        answers(
            &mut pane,
            &[format!("\x1b[31m{long}\x1b[0m\r\nshort").as_bytes()],
        );
        let Answer::Text { text, truncated } = pane.read_rows(6).unwrap() else {
            panic!("not a text");
        };
        assert!(!truncated, "{text:?}");
        let plain: Vec<String> = text.lines().map(strip_escapes).collect();
        assert_eq!(plain, vec![long.clone(), "short".to_owned()], "{text:?}");
        let first = text.lines().next().unwrap();
        assert!(
            first.contains("\x1b[31m") || first.contains("\x1b[38;5;1m"),
            "the color was lost: {text:?}"
        );
    }

    /// One soft-wrapped line over a 200-row by 300-column screen whose every
    /// character changes between two 24-bit colors, which the formatter
    /// writes as about 1.2 MiB: past the read's bound with no line break to
    /// cut at.
    fn one_wide_colored_line() -> String {
        (0..60_000)
            .map(|cell| {
                if cell % 2 == 0 {
                    "\x1b[38;2;255;0;0mx"
                } else {
                    "\x1b[38;2;0;0;255my"
                }
            })
            .collect()
    }

    /// What a cut read of the last rows must be: within the bound and short
    /// of it by less than the slack, ending with `newest`, and opening with
    /// a whole style, the color its first character was drawn in.
    fn assert_cut_keeps_the_newest(pane: &Pane, newest: &str) {
        let Answer::Text { text, truncated } = pane.read_rows(2000).unwrap() else {
            panic!("not a text");
        };
        assert!(truncated);
        assert!(text.len() <= MAX_READ_BYTES, "{}", text.len());
        assert!(
            text.len() + styled::CUT_SLACK > MAX_READ_BYTES,
            "a cut read kept only {} bytes",
            text.len()
        );
        assert!(
            strip_escapes(&text).trim_end().ends_with(newest),
            "{:?}",
            &text[text.len() - 64..]
        );
        let first = text.find(['x', 'y']).unwrap();
        let opened = &text[..first];
        assert!(opened.starts_with('\x1b'), "{opened:?}");
        let color = if text[first..].starts_with('x') {
            "38;2;255;0;0m"
        } else {
            "38;2;0;0;255m"
        };
        assert!(opened.contains(color), "{opened:?}");
    }

    #[test]
    fn a_read_of_one_line_past_the_bound_keeps_its_newest_part_in_its_color() {
        let mut pane = Pane::new(
            Size {
                rows: 200,
                cols: 300,
            },
            None,
        )
        .unwrap();
        answers(
            &mut pane,
            &[format!("{}END", one_wide_colored_line()).as_bytes()],
        );
        assert_cut_keeps_the_newest(&pane, "END");
    }

    /// A line past the bound above a short newest one: the cut keeps the
    /// newest line and fills the bound from the long one, so a reader
    /// whose own bound is smaller sees that it was cut.
    #[test]
    fn a_read_of_a_long_old_line_and_a_short_newest_one_keeps_both() {
        let mut pane = Pane::new(
            Size {
                rows: 200,
                cols: 300,
            },
            None,
        )
        .unwrap();
        answers(
            &mut pane,
            &[format!("{}\x1b[0m\r\nEND", one_wide_colored_line()).as_bytes()],
        );
        assert_cut_keeps_the_newest(&pane, "\nEND");
    }

    /// `text` without its escape sequences (CSI and the line's `\r`).
    fn strip_escapes(text: &str) -> String {
        let mut plain = String::new();
        let mut chars = text.chars();
        while let Some(ch) = chars.next() {
            match ch {
                '\x1b' => {
                    if chars.next() == Some('[') {
                        for end in chars.by_ref() {
                            if ('@'..='~').contains(&end) {
                                break;
                            }
                        }
                    }
                }
                '\r' => {}
                other => plain.push(other),
            }
        }
        plain
    }

    /// The rows a read gives as line numbers, in order: each row of
    /// [`numbered`] is its number.
    fn numbers(pane: &Pane) -> Vec<u64> {
        let Answer::Text { text, truncated } = pane.read(u16::MAX).unwrap() else {
            panic!("not a text");
        };
        // Every row the parser holds, uncut, so a row missing is one the
        // scrollback dropped.
        assert!(!truncated && text.len() < MAX_READ_BYTES);
        text.lines()
            .map(|line| line.trim().parse().unwrap())
            .collect()
    }

    fn numbered(pane: &mut Pane, from: u64, to: u64) {
        let lines: String = (from..to).map(|row| format!("{row}\r\n")).collect();
        answers(pane, &[lines.as_bytes()]);
    }

    #[test]
    fn a_full_scrollback_drops_its_oldest_rows_first_and_keeps_its_size() {
        // 20 000 rows of 120 columns are far past the 2 MiB budget.
        let mut pane = Pane::new(
            Size {
                rows: 40,
                cols: 120,
            },
            None,
        )
        .unwrap();
        numbered(&mut pane, 0, 20_000);
        let first = numbers(&pane);
        numbered(&mut pane, 20_000, 40_000);
        let second = numbers(&pane);
        for kept in [&first, &second] {
            // The newest rows, every one of them, in order: what was dropped
            // is the oldest.
            assert!(kept[0] > 0, "no row was dropped");
            assert!(
                kept.windows(2).all(|pair| pair[1] == pair[0] + 1),
                "the rows kept are not the newest in order"
            );
        }
        assert_eq!(*first.last().unwrap(), 19_999);
        assert_eq!(*second.last().unwrap(), 39_999);
        // Twice the rows fed, no more held than the budget held before: it
        // is dropped by whole pages, so the count moves by a few rows.
        assert!(
            second.len() < first.len() * 11 / 10,
            "{} rows, then {}",
            first.len(),
            second.len()
        );
    }

    #[test]
    fn a_read_past_its_byte_bound_keeps_the_newest_text() {
        // Each cell carries a letter and four combining marks, nine bytes,
        // so 512 rows of 512 hold far more than the bound.
        let mut pane = Pane::new(
            Size {
                rows: 512,
                cols: 512,
            },
            None,
        )
        .unwrap();
        let cell = "e\u{301}\u{302}\u{303}\u{304}";
        let mut screen = String::new();
        for row in 0..512 {
            screen.push_str(&format!("\x1b[{};1H", row + 1));
            screen.push_str(&cell.repeat(500));
            screen.push_str(&format!("{row:>12}"));
        }
        answers(&mut pane, &[screen.as_bytes()]);
        let Answer::Text { text, truncated } = pane.read(512).unwrap() else {
            panic!("not a text");
        };
        assert!(truncated);
        assert!(text.len() <= MAX_READ_BYTES, "{}", text.len());
        assert!(text.len() > MAX_READ_BYTES - 16, "{}", text.len());
        assert!(
            text.ends_with(&format!("{:>12}", 511)),
            "the newest row was cut"
        );
        assert!(
            !text.contains(&format!("{:>12}\n", 0)),
            "the oldest row was kept"
        );
    }
}
