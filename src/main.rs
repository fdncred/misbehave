//! Exits with the terminal broken in the way the flags ask for, to test how
//! shells and line editors recover from programs that do this by accident.

#[cfg(unix)]
#[path = "unix.rs"]
mod platform;
#[cfg(windows)]
#[path = "windows.rs"]
mod platform;
mod tricks;

use clap::{Arg, ArgAction, ArgMatches, Command, value_parser};
use platform::Terminal;
use std::{env, io, process, process::ExitCode, thread, time::Duration};
use tricks::{Damage, GROUPS, Trick};

/// Set in the copy that `--late` starts, to the number of milliseconds to wait
const LATE_COPY: &str = "MISBEHAVE_LATE_COPY";

fn main() -> ExitCode {
    let matches = cli().get_matches();
    match run(&matches) {
        Ok(code) => ExitCode::from(code),
        Err(err) => {
            eprintln!("misbehave: {err}");
            ExitCode::FAILURE
        }
    }
}

fn run(matches: &ArgMatches) -> io::Result<u8> {
    if let Some(wait) = env::var(LATE_COPY).ok().and_then(|ms| ms.parse().ok()) {
        platform::prepare_late_copy();
        thread::sleep(Duration::from_millis(wait));
        misbehave(matches)?;
        // How to exit is for the first process, the one the shell waited for.
        return Ok(0);
    }

    if let Some(wait) = matches.get_one::<u64>("late") {
        process::Command::new(env::current_exe()?)
            .args(env::args_os().skip(1))
            .env(LATE_COPY, wait.to_string())
            .spawn()?;
    } else {
        misbehave(matches)?;
    }

    if matches.get_flag("crash") {
        process::abort();
    }
    Ok(matches.get_one("exit-code").copied().unwrap_or(0))
}

/// Does everything the flags ask for except exiting
fn misbehave(matches: &ArgMatches) -> io::Result<()> {
    let terminal = Terminal::open()?;

    if matches.get_flag("restore") {
        restore(&terminal)?;
    }

    let chosen: Vec<&Trick> = tricks::all()
        .filter(|trick| matches.get_flag(trick.flag))
        .collect();
    for trick in chosen {
        match trick.damage {
            Damage::Print { bytes, .. } => terminal.write(bytes)?,
            Damage::Mode(change) => change(&terminal)?,
        }
    }

    if matches.get_flag("status") {
        print!("{}", terminal.status()?);
    }
    Ok(())
}

/// Undoes every trick, whether or not it was used
fn restore(terminal: &Terminal) -> io::Result<()> {
    terminal.restore_mode()?;
    // End a string left open by `--open-osc` or `--open-dcs` first, or the
    // terminal swallows the rest.
    terminal.write(b"\x1b\\")?;
    for trick in tricks::all() {
        if let Damage::Print { undo, .. } = trick.damage {
            terminal.write(undo)?;
        }
    }
    // Some of these move the cursor, so put it on the last line.
    terminal.write(b"\x1b[999;1H")
}

fn cli() -> Command {
    let switch = |name: &'static str, help: &'static str| {
        Arg::new(name)
            .long(name)
            .help(help)
            .action(ArgAction::SetTrue)
    };

    let mut command = Command::new("misbehave")
        .version(env!("CARGO_PKG_VERSION"))
        .about("Exits with your terminal broken in the way you asked for, to test shells and line editors")
        .after_help("Flags combine. `misbehave --restore` undoes the damage.")
        .arg_required_else_help(true)
        .arg(switch("restore", "Undo everything below. Runs before any other flag"))
        .arg(switch("status", "Print the terminal mode. Runs after any other flag"))
        .next_help_heading("How to exit")
        .arg(
            Arg::new("late")
                .long("late")
                .value_name("MS")
                .help("Exit now and do the damage from a background copy after MS milliseconds, once the shell is back at its prompt")
                .num_args(0..=1)
                .require_equals(true)
                .default_missing_value("2000")
                .value_parser(value_parser!(u64).range(..=60_000)),
        )
        .arg(
            Arg::new("exit-code")
                .long("exit-code")
                .value_name("CODE")
                .help("Exit with this code")
                .value_parser(value_parser!(u8)),
        )
        .arg(switch("crash", "Abort instead of exiting"));

    for group in GROUPS {
        command = command.next_help_heading(group.heading);
        for trick in group.tricks {
            let help = match trick.damage {
                Damage::Print { bytes, .. } => {
                    format!("{} [{}]", trick.help, bytes.escape_ascii())
                }
                Damage::Mode(_) => trick.help.to_string(),
            };
            command = command.arg(switch(trick.flag, "").help(help));
        }
    }
    command
}

#[cfg(test)]
mod tests {
    /// Catches two tricks with the same flag, among other things
    #[test]
    fn flags_are_valid() {
        super::cli().debug_assert();
    }
}
