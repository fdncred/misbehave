//! Terminal access on Windows, through `CONIN$`, `CONOUT$` and the console mode
//!
//! The mode belongs to the console, not to a process, so whatever is set here
//! stays set for the shell and for everything it runs later.

use crate::tricks::{Group, mode};
use std::{
    fs::{File, OpenOptions},
    io::{self, Write},
    os::windows::io::AsRawHandle,
};
use windows_sys::{
    Win32::{
        Globalization::GetOEMCP,
        System::Console::{
            CONSOLE_MODE, DISABLE_NEWLINE_AUTO_RETURN, ENABLE_AUTO_POSITION, ENABLE_ECHO_INPUT,
            ENABLE_EXTENDED_FLAGS, ENABLE_INSERT_MODE, ENABLE_LINE_INPUT,
            ENABLE_LVB_GRID_WORLDWIDE, ENABLE_MOUSE_INPUT, ENABLE_PROCESSED_INPUT,
            ENABLE_PROCESSED_OUTPUT, ENABLE_QUICK_EDIT_MODE, ENABLE_VIRTUAL_TERMINAL_INPUT,
            ENABLE_VIRTUAL_TERMINAL_PROCESSING, ENABLE_WINDOW_INPUT, ENABLE_WRAP_AT_EOL_OUTPUT,
            GetConsoleCP, GetConsoleMode, GetConsoleOutputCP, SetConsoleCP, SetConsoleMode,
            SetConsoleOutputCP,
        },
    },
    core::BOOL,
};

/// Windows-1252: always installed, and neither of the usual console code
/// pages, 437 and 65001
const WRONG_CODE_PAGE: u32 = 1252;

pub const MODES: Group = Group {
    heading: "Console mode (Windows)",
    tricks: &[
        mode(
            "vt-input",
            "Leave ENABLE_VIRTUAL_TERMINAL_INPUT on, as gopass does, so keys arrive as escape sequences",
            |terminal| change(&terminal.input, ENABLE_VIRTUAL_TERMINAL_INPUT, 0),
        ),
        mode(
            "raw",
            "Turn off line, echo and processed input, as a crashed editor does",
            |terminal| {
                let cooked = ENABLE_LINE_INPUT | ENABLE_ECHO_INPUT | ENABLE_PROCESSED_INPUT;
                change(&terminal.input, 0, cooked)
            },
        ),
        mode(
            "no-echo",
            "Turn off ENABLE_ECHO_INPUT, so typing is invisible",
            |terminal| change(&terminal.input, 0, ENABLE_ECHO_INPUT),
        ),
        mode(
            "no-signals",
            "Turn off ENABLE_PROCESSED_INPUT, so Ctrl+C is an ordinary key",
            |terminal| change(&terminal.input, 0, ENABLE_PROCESSED_INPUT),
        ),
        mode(
            "no-quick-edit",
            "Turn off ENABLE_QUICK_EDIT_MODE, so the mouse sends events instead of selecting text",
            |terminal| {
                change(
                    &terminal.input,
                    ENABLE_MOUSE_INPUT | ENABLE_EXTENDED_FLAGS,
                    ENABLE_QUICK_EDIT_MODE,
                )
            },
        ),
        mode(
            "no-vt-output",
            "Turn off ENABLE_VIRTUAL_TERMINAL_PROCESSING, so colors print as ESC [ 31 m",
            |terminal| change(&terminal.output, 0, ENABLE_VIRTUAL_TERMINAL_PROCESSING),
        ),
        mode(
            "no-output-processing",
            "Turn off ENABLE_PROCESSED_OUTPUT, so a newline prints as a symbol",
            |terminal| change(&terminal.output, 0, ENABLE_PROCESSED_OUTPUT),
        ),
        mode(
            "no-newline-return",
            "Turn on DISABLE_NEWLINE_AUTO_RETURN, so each line starts where the last one ended",
            |terminal| change(&terminal.output, DISABLE_NEWLINE_AUTO_RETURN, 0),
        ),
        mode(
            "no-console-wrap",
            "Turn off ENABLE_WRAP_AT_EOL_OUTPUT",
            |terminal| change(&terminal.output, 0, ENABLE_WRAP_AT_EOL_OUTPUT),
        ),
        mode(
            "code-page",
            "Switch both console code pages to 1252, so UTF-8 from later programs is garbled",
            |_| set_code_pages(WRONG_CODE_PAGE),
        ),
    ],
};

const INPUT_NAMES: &[(CONSOLE_MODE, &str)] = &[
    (ENABLE_PROCESSED_INPUT, "PROCESSED_INPUT"),
    (ENABLE_LINE_INPUT, "LINE_INPUT"),
    (ENABLE_ECHO_INPUT, "ECHO_INPUT"),
    (ENABLE_WINDOW_INPUT, "WINDOW_INPUT"),
    (ENABLE_MOUSE_INPUT, "MOUSE_INPUT"),
    (ENABLE_INSERT_MODE, "INSERT_MODE"),
    (ENABLE_QUICK_EDIT_MODE, "QUICK_EDIT_MODE"),
    (ENABLE_EXTENDED_FLAGS, "EXTENDED_FLAGS"),
    (ENABLE_AUTO_POSITION, "AUTO_POSITION"),
    (ENABLE_VIRTUAL_TERMINAL_INPUT, "VIRTUAL_TERMINAL_INPUT"),
];

const OUTPUT_NAMES: &[(CONSOLE_MODE, &str)] = &[
    (ENABLE_PROCESSED_OUTPUT, "PROCESSED_OUTPUT"),
    (ENABLE_WRAP_AT_EOL_OUTPUT, "WRAP_AT_EOL_OUTPUT"),
    (
        ENABLE_VIRTUAL_TERMINAL_PROCESSING,
        "VIRTUAL_TERMINAL_PROCESSING",
    ),
    (DISABLE_NEWLINE_AUTO_RETURN, "DISABLE_NEWLINE_AUTO_RETURN"),
    (ENABLE_LVB_GRID_WORLDWIDE, "LVB_GRID_WORLDWIDE"),
];

pub struct Terminal {
    input: File,
    output: File,
}

impl Terminal {
    pub fn open() -> io::Result<Self> {
        let open = |name| OpenOptions::new().read(true).write(true).open(name);
        Ok(Self {
            input: open("CONIN$")?,
            output: open("CONOUT$")?,
        })
    }

    /// Writes `bytes` with escape sequences understood, whatever mode the
    /// console is in.
    ///
    /// Afterwards this turns off only the flags it turned on. Some sequences
    /// change the mode themselves, such as `--no-wrap`, and putting the whole
    /// old mode back would undo them.
    pub fn write(&self, bytes: &[u8]) -> io::Result<()> {
        let needed = ENABLE_PROCESSED_OUTPUT | ENABLE_VIRTUAL_TERMINAL_PROCESSING;
        let added = needed & !console_mode(&self.output)?;
        change(&self.output, added, 0)?;
        let written = (&self.output).write_all(bytes);
        change(&self.output, 0, added)?;
        written
    }

    /// Puts the console mode back to the defaults, plus the escape sequence
    /// output that every shell turns on
    pub fn restore_mode(&self) -> io::Result<()> {
        set_console_mode(
            &self.input,
            ENABLE_PROCESSED_INPUT
                | ENABLE_LINE_INPUT
                | ENABLE_ECHO_INPUT
                | ENABLE_MOUSE_INPUT
                | ENABLE_INSERT_MODE
                | ENABLE_QUICK_EDIT_MODE
                | ENABLE_EXTENDED_FLAGS
                | ENABLE_AUTO_POSITION,
        )?;
        set_console_mode(
            &self.output,
            ENABLE_PROCESSED_OUTPUT
                | ENABLE_WRAP_AT_EOL_OUTPUT
                | ENABLE_VIRTUAL_TERMINAL_PROCESSING,
        )?;
        // SAFETY: GetOEMCP takes no arguments and only returns a number.
        set_code_pages(unsafe { GetOEMCP() })
    }

    /// The console mode as it is now, one line per field
    pub fn status(&self) -> io::Result<String> {
        let input = console_mode(&self.input)?;
        let output = console_mode(&self.output)?;
        // SAFETY: both functions take no arguments and only return a number.
        let (input_page, output_page) = unsafe { (GetConsoleCP(), GetConsoleOutputCP()) };
        Ok(format!(
            "input     0x{input:04x}  {}\noutput    0x{output:04x}  {}\ncodepage  input {input_page}, output {output_page}\n",
            describe(input, INPUT_NAMES),
            describe(output, OUTPUT_NAMES),
        ))
    }
}

/// A `--late` copy needs no setup here: any process in the console may change
/// its mode.
pub fn prepare_late_copy() {}

/// Turns the `set` flags on and the `clear` flags off
fn change(console: &File, set: CONSOLE_MODE, clear: CONSOLE_MODE) -> io::Result<()> {
    set_console_mode(console, (console_mode(console)? | set) & !clear)
}

fn console_mode(console: &File) -> io::Result<CONSOLE_MODE> {
    let mut mode = 0;
    // SAFETY: the handle is open for as long as `console` is borrowed, and
    // `mode` outlives the call.
    check(unsafe { GetConsoleMode(console.as_raw_handle(), &mut mode) })?;
    Ok(mode)
}

fn set_console_mode(console: &File, mode: CONSOLE_MODE) -> io::Result<()> {
    // SAFETY: the handle is open for as long as `console` is borrowed.
    check(unsafe { SetConsoleMode(console.as_raw_handle(), mode) })
}

fn set_code_pages(page: u32) -> io::Result<()> {
    // SAFETY: both functions take a plain number and reject a bad one.
    check(unsafe { SetConsoleCP(page) })?;
    check(unsafe { SetConsoleOutputCP(page) })
}

/// Turns a Win32 success flag into a `Result`
fn check(succeeded: BOOL) -> io::Result<()> {
    if succeeded == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

/// The names of the flags that are on in `mode`
fn describe(mode: CONSOLE_MODE, names: &[(CONSOLE_MODE, &str)]) -> String {
    names
        .iter()
        .filter(|(flag, _)| mode & flag != 0)
        .map(|(_, name)| *name)
        .collect::<Vec<_>>()
        .join(" ")
}
