//! The ways to break a terminal, one [`Trick`] per flag.
//!
//! This file holds the ones that are only bytes written to the terminal, which
//! work anywhere. The ones that change the tty or console mode are in the
//! platform module, `unix.rs` or `windows.rs`.

use crate::platform::Terminal;
use std::io;

/// Flags that share a heading in `--help`
pub struct Group {
    pub heading: &'static str,
    pub tricks: &'static [Trick],
}

/// One way to break the terminal, turned on by `--{flag}`
pub struct Trick {
    pub flag: &'static str,
    pub help: &'static str,
    pub damage: Damage,
}

pub enum Damage {
    /// Bytes to write, and the bytes `--restore` writes to undo them
    Print {
        bytes: &'static [u8],
        undo: &'static [u8],
    },
    /// A change to the tty or console mode, undone by `Terminal::restore_mode`
    Mode(fn(&Terminal) -> io::Result<()>),
}

/// Shorthand for a [`Damage::Print`] trick
const fn print(
    flag: &'static str,
    help: &'static str,
    bytes: &'static [u8],
    undo: &'static [u8],
) -> Trick {
    Trick {
        flag,
        help,
        damage: Damage::Print { bytes, undo },
    }
}

/// Shorthand for a [`Damage::Mode`] trick
pub const fn mode(
    flag: &'static str,
    help: &'static str,
    change: fn(&Terminal) -> io::Result<()>,
) -> Trick {
    Trick {
        flag,
        help,
        damage: Damage::Mode(change),
    }
}

/// Every flag on this platform, in the order the damage happens.
///
/// Two places depend on the order. Leaving the alternate screen also brings
/// back a saved cursor state, so `alt-screen` comes first and the undos after
/// it win. An unterminated string swallows what follows it, so `open-osc` and
/// `open-dcs` are the last bytes written.
pub const GROUPS: &[Group] = &[
    Group {
        heading: "Screen and cursor",
        tricks: &[
            print(
                "alt-screen",
                "Stay on the alternate screen",
                b"\x1b[?1049h",
                b"\x1b[?1049l",
            ),
            print(
                "hide-cursor",
                "Leave the cursor hidden",
                b"\x1b[?25l",
                b"\x1b[?25h",
            ),
            print(
                "cursor-shape",
                "Leave a blinking underline cursor",
                b"\x1b[3 q",
                b"\x1b[0 q",
            ),
            print(
                "cursor-home",
                "Leave the cursor in the top left corner, on top of older output",
                b"\x1b[H",
                b"",
            ),
            print(
                "scroll-region",
                "Scroll only rows 3 to 8",
                b"\x1b[3;8r",
                b"\x1b[r",
            ),
            print(
                "side-margins",
                "Keep output between columns 10 and 40",
                b"\x1b[?69h\x1b[10;40s",
                b"\x1b[?69l",
            ),
            print(
                "origin-mode",
                "Count cursor positions from the scroll region, not the screen. Add --scroll-region to see it",
                b"\x1b[?6h",
                b"\x1b[?6l",
            ),
            print(
                "no-wrap",
                "Turn off line wrapping, so long lines pile up in the last column",
                b"\x1b[?7l",
                b"\x1b[?7h",
            ),
            print(
                "insert-mode",
                "Make new text push old text to the right instead of replacing it",
                b"\x1b[4h",
                b"\x1b[4l",
            ),
            print(
                "newline-mode",
                "Make Enter send CR LF and a line feed return to column 1",
                b"\x1b[20h",
                b"\x1b[20l",
            ),
            print(
                "clear-tabs",
                "Remove every tab stop",
                b"\x1b[3g",
                b"\x1b[?5W",
            ),
            print(
                "sync-output",
                "Start a synchronized update and never end it, so the screen freezes until the terminal gives up",
                b"\x1b[?2026h",
                b"\x1b[?2026l",
            ),
        ],
    },
    Group {
        heading: "Text",
        tricks: &[
            print(
                "colors",
                "Leave bold underlined red on yellow turned on",
                b"\x1b[1;4;31;43m",
                b"\x1b[0m",
            ),
            print(
                "invisible",
                "Leave concealed text turned on",
                b"\x1b[8m",
                b"\x1b[0m",
            ),
            print(
                "reverse-screen",
                "Swap foreground and background for the whole screen",
                b"\x1b[?5h",
                b"\x1b[?5l",
            ),
            print(
                "line-drawing",
                "Switch to the line drawing character set, so lowercase letters become box pieces",
                b"\x1b(0",
                b"\x1b(B",
            ),
            print(
                "shift-out",
                "The same through the second character set and a stray SO byte, as from printing a binary file",
                b"\x1b)0\x0e",
                b"\x0f\x1b)B",
            ),
            print(
                "hyperlink",
                "Open a hyperlink and never close it",
                b"\x1b]8;;https://example.com/misbehave\x1b\\",
                b"\x1b]8;;\x1b\\",
            ),
            print(
                "palette",
                "Change the default colors to dark gray on nearly black",
                b"\x1b]10;#303030\x1b\\\x1b]11;#202020\x1b\\",
                b"\x1b]110\x1b\\\x1b]111\x1b\\",
            ),
            print(
                "title",
                "Leave a window title behind",
                b"\x1b]2;misbehave was here\x1b\\",
                b"\x1b]2;\x1b\\",
            ),
        ],
    },
    Group {
        heading: "What the terminal sends for keys and the mouse",
        tricks: &[
            print(
                "mouse",
                "Leave mouse reporting on, so the mouse sends escape sequences",
                b"\x1b[?1000h\x1b[?1002h\x1b[?1003h\x1b[?1006h",
                b"\x1b[?1006l\x1b[?1003l\x1b[?1002l\x1b[?1000l",
            ),
            print(
                "focus-events",
                "Report when the window gains or loses focus",
                b"\x1b[?1004h",
                b"\x1b[?1004l",
            ),
            print(
                "bracketed-paste",
                "Leave bracketed paste on",
                b"\x1b[?2004h",
                b"\x1b[?2004l",
            ),
            print(
                "app-cursor",
                "Make arrow keys send ESC O A instead of ESC [ A",
                b"\x1b[?1h",
                b"\x1b[?1l",
            ),
            print(
                "app-keypad",
                "Put the number pad in application mode",
                b"\x1b=",
                b"\x1b>",
            ),
            print(
                "kitty-keys",
                "Push every kitty keyboard protocol flag and never pop them",
                b"\x1b[>31u",
                b"\x1b[<99u",
            ),
            print(
                "modify-other-keys",
                "Turn on xterm's modifyOtherKeys, so Ctrl+C arrives as an escape sequence",
                b"\x1b[>4;2m",
                b"\x1b[>4;0m",
            ),
            print(
                "win32-input",
                "Ask the terminal to send Windows key records, as a dropped ssh session to Windows can",
                b"\x1b[?9001h",
                b"\x1b[?9001l",
            ),
            print(
                "stray-replies",
                "Ask the terminal three questions and exit before the answers arrive",
                b"\x1b[c\x1b[>c\x1b[6n",
                b"",
            ),
        ],
    },
    crate::platform::MODES,
    Group {
        heading: "Broken output",
        tricks: &[
            print(
                "stray-output",
                "Print two lines. Add --late to print them over the prompt",
                b"misbehave: stray output\nmisbehave: that nobody asked for\n",
                b"",
            ),
            print(
                "invalid-utf8",
                "Print bytes that are not UTF-8",
                b"misbehave: \xff\xfe\xc3\x28\xf0\x9f\n",
                b"",
            ),
            print(
                "no-newline",
                "Print text with no newline at the end",
                b"misbehave: no newline after this",
                b"",
            ),
            print(
                "open-osc",
                "Start a window title and never end it, so the terminal swallows what follows",
                b"\x1b]2;misbehave: ",
                b"\x1b\\",
            ),
            print(
                "open-dcs",
                "The same with a device control string",
                b"\x1bPmisbehave: ",
                b"\x1b\\",
            ),
        ],
    },
];

/// Every trick on this platform, in the order the damage happens
pub fn all() -> impl Iterator<Item = &'static Trick> {
    GROUPS.iter().flat_map(|group| group.tricks)
}
