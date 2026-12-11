//! Terminal access on Unix, through `/dev/tty` and termios

use crate::tricks::{Group, mode};
use rustix::{
    fs::{OFlags, fcntl_getfl, fcntl_setfl},
    termios::{
        InputModes, LocalModes, OptionalActions, OutputModes, SpecialCodeIndex, Termios, Winsize,
        tcgetattr, tcgetwinsize, tcsetattr, tcsetwinsize,
    },
};
use std::{
    fs::{File, OpenOptions},
    io::{self, Write},
};

pub const MODES: Group = Group {
    heading: "Terminal mode (Unix)",
    tricks: &[
        mode(
            "raw",
            "Leave the terminal in raw mode, as a crashed editor does",
            |terminal| terminal.change(Termios::make_raw),
        ),
        mode(
            "no-echo",
            "Turn off ECHO, so typing is invisible",
            |terminal| terminal.change(|termios| termios.local_modes -= LocalModes::ECHO),
        ),
        mode(
            "no-signals",
            "Turn off ISIG, so Ctrl+C and Ctrl+Z are ordinary bytes",
            |terminal| terminal.change(|termios| termios.local_modes -= LocalModes::ISIG),
        ),
        mode(
            "no-output-processing",
            "Turn off OPOST, so each line starts where the last one ended",
            |terminal| terminal.change(|termios| termios.output_modes -= OutputModes::OPOST),
        ),
        mode(
            "no-enter",
            "Turn off ICRNL, so Enter is ^M and programs that read lines never see one",
            |terminal| terminal.change(|termios| termios.input_modes -= InputModes::ICRNL),
        ),
        mode(
            "nonblocking",
            "Leave O_NONBLOCK on stdin, which the shell shares, so reads fail with EAGAIN",
            |_| set_nonblocking(true),
        ),
        mode(
            "zero-size",
            "Set the window size to 0 by 0. Resize the window to recover",
            |terminal| Ok(tcsetwinsize(&terminal.tty, winsize(0, 0))?),
        ),
    ],
};

pub struct Terminal {
    tty: File,
}

impl Terminal {
    pub fn open() -> io::Result<Self> {
        let tty = OpenOptions::new().read(true).write(true).open("/dev/tty")?;
        Ok(Self { tty })
    }

    pub fn write(&self, bytes: &[u8]) -> io::Result<()> {
        (&self.tty).write_all(bytes)
    }

    /// Puts the terminal mode back to what `stty sane` gives
    pub fn restore_mode(&self) -> io::Result<()> {
        set_nonblocking(false)?;
        self.change(|termios| {
            termios.input_modes -=
                InputModes::IGNBRK | InputModes::INLCR | InputModes::IGNCR | InputModes::ISTRIP;
            termios.input_modes |=
                InputModes::BRKINT | InputModes::ICRNL | InputModes::IXON | InputModes::IMAXBEL;
            termios.output_modes -= OutputModes::OCRNL;
            termios.output_modes |= OutputModes::OPOST | OutputModes::ONLCR;
            termios.local_modes |= LocalModes::ICANON
                | LocalModes::ISIG
                | LocalModes::IEXTEN
                | LocalModes::ECHO
                | LocalModes::ECHOE
                | LocalModes::ECHOK
                | LocalModes::ECHOCTL
                | LocalModes::ECHOKE;
            termios.special_codes[SpecialCodeIndex::VMIN] = 1;
            termios.special_codes[SpecialCodeIndex::VTIME] = 0;
        })
    }

    /// The terminal mode as it is now, one line per field
    pub fn status(&self) -> io::Result<String> {
        let termios = tcgetattr(&self.tty)?;
        let size = tcgetwinsize(&self.tty)?;
        let names = |names: Vec<&str>| names.join(" ");
        let nonblocking = fcntl_getfl(rustix::stdio::stdin())?.contains(OFlags::NONBLOCK);
        Ok(format!(
            "input   {}\noutput  {}\nlocal   {}\nstdin   {}\nsize    {} columns, {} rows\n",
            names(termios.input_modes.iter_names().map(|(n, _)| n).collect()),
            names(termios.output_modes.iter_names().map(|(n, _)| n).collect()),
            names(termios.local_modes.iter_names().map(|(n, _)| n).collect()),
            if nonblocking {
                "O_NONBLOCK"
            } else {
                "blocking"
            },
            size.ws_col,
            size.ws_row,
        ))
    }

    fn change(&self, change: impl FnOnce(&mut Termios)) -> io::Result<()> {
        let mut termios = tcgetattr(&self.tty)?;
        change(&mut termios);
        Ok(tcsetattr(&self.tty, OptionalActions::Now, &termios)?)
    }
}

/// Lets a `--late` copy change the terminal mode.
///
/// By then the shell has taken the terminal back, and the kernel stops a
/// background process that changes the mode unless it ignores SIGTTOU.
pub fn prepare_late_copy() {
    // SAFETY: SIG_IGN installs no handler, so no code runs on the signal.
    unsafe {
        libc::signal(libc::SIGTTOU, libc::SIG_IGN);
    }
}

/// Sets O_NONBLOCK on stdin itself rather than on `/dev/tty`: the flag belongs
/// to the open file, and the shell shares stdin with its children.
fn set_nonblocking(on: bool) -> io::Result<()> {
    let stdin = rustix::stdio::stdin();
    let mut flags = fcntl_getfl(stdin)?;
    flags.set(OFlags::NONBLOCK, on);
    Ok(fcntl_setfl(stdin, flags)?)
}

fn winsize(ws_col: u16, ws_row: u16) -> Winsize {
    Winsize {
        ws_col,
        ws_row,
        ws_xpixel: 0,
        ws_ypixel: 0,
    }
}
