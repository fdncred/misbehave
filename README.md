# misbehave

Some programs exit and leave your terminal broken. `misbehave` does it on purpose, one flag per kind of damage, so you can see what your shell or line editor does next.

If a flag leaves the next prompt broken, the shell or line editor has something to fix.

```nu
misbehave --raw                    # leave the terminal in raw mode
misbehave --mouse --hide-cursor    # flags combine
misbehave --late=3000 --colors     # do it 3 seconds after exiting, over the prompt
misbehave --status                 # print the terminal mode
misbehave --restore                # undo everything
```

`misbehave --help` lists every flag, with the bytes it writes. A flag that can't work on your platform is an error, so `--vt-input` on macOS fails instead of doing nothing.

## Install

```nu
cargo install --path .
```

## What happens in which order

`--restore` runs first, then the damage in the order of `--help`, then `--status`. So `misbehave --restore --raw --status` starts from a known state and shows what `--raw` did to it.

Everything goes to the terminal itself, `/dev/tty` or `CONOUT$`. Redirecting stdout only affects `--status`.

## Getting your terminal back

`misbehave --restore` undoes the flags. If the prompt no longer accepts Enter, you can't type that, so start the rescue first:

```nu
misbehave --late=20000 --restore; misbehave --vt-input
```

Twenty seconds later Enter works again. Press it once, because Ctrl+C stays dead until the next prompt.

`--restore` can't bring back three things. After `--zero-size` you have to resize the window. A custom code page goes back to the system default. The window title ends up empty.

## What breaks nushell, by OS

Each flag ran in its own nu, with the next commands typed at the following prompt. Tested on 2026-12-11 with nushell main, a5fbfebd2 on macOS and Linux and 35d699790 on Windows, without the two PRs below. Nu ran with `--no-config-file` in the Rex terminal, and Linux was Ubuntu under WSL. Other terminals can differ, above all for the keyboard flags.

In WSL, the Windows console sits between nu and the terminal. That is probably why `--focus-events`, `--win32-input` and `--newline-mode` differ from macOS. Nobody has tested a Linux desktop yet, so expect those three rows to differ there.

- **breaks** means the prompt, the keys or nu's own output are visibly wrong.
- **leaks** means nu keeps working, but the damage is still there for every program you run next.
- **heals** means nu or reedline repaired it by the next prompt.
- A dash means the OS has no such flag.

| Flag | macOS | Linux | Windows | What goes wrong |
| --- | --- | --- | --- | --- |
| `--vt-input` | - | - | breaks | Enter, Backspace and Ctrl+C stop working, and Left prints `[D` |
| `--kitty-keys` | breaks | breaks | breaks | Ctrl+C can't stop the next program. On Windows, Enter, Backspace and Ctrl+C also stop working at the prompt, and Enter prints `[13u` |
| `--raw` | breaks | breaks | heals | Ctrl+C can't stop the next program, and tables print as a staircase |
| `--no-signals` | breaks | breaks | heals | Ctrl+C can't stop the next program |
| `--no-output-processing` | breaks | breaks | breaks | Tables print as a staircase. Windows heals, but prints `]133;D;0` and other codes as text first |
| `--no-newline-return` | - | - | breaks | Tables print as a staircase |
| `--no-console-wrap` | - | - | breaks | Typing a long line overwrites the prompt |
| `--no-wrap` | breaks | breaks | breaks | Typing a long line erases the output above it, or the prompt on Windows |
| `--scroll-region` | breaks | breaks | breaks | Everything is squeezed into rows 3 to 8, and the rest is lost |
| `--side-margins` | breaks | breaks | breaks | Prompt and output are scrambled between columns 10 and 40 |
| `--line-drawing` | breaks | breaks | breaks | Lowercase letters turn into box pieces |
| `--shift-out` | breaks | breaks | breaks | The same |
| `--alt-screen` | breaks | breaks | breaks | Earlier output is gone, because nu stays on the alternate screen |
| `--zero-size` | breaks | breaks | - | Tables don't print: `Couldn't fit table into 0 columns!` |
| `--stray-replies` | breaks | breaks | breaks | The terminal's answers end up in the command line, so `print ok` runs as `1;0;0cprint ok` |
| `--hyperlink` | breaks | breaks | breaks | Everything printed later is one link |
| `--clear-tabs` | breaks | breaks | breaks | A tab jumps to the last column |
| `--reverse-screen` | breaks | breaks | breaks | Colors stay swapped |
| `--palette` | breaks | breaks | breaks | The changed default colors stay |
| `--no-echo` | leaks | leaks | heals | Programs that read a line don't show what you type |
| `--no-enter` | leaks | leaks | - | Programs that read a line never see Enter |
| `--nonblocking` | leaks | leaks | - | Programs that read stdin fail with EAGAIN |
| `--mouse` | leaks | leaks | leaks | The mouse sends escape sequences to the next program |
| `--focus-events` | leaks | no effect | no effect | The same for window focus. The Windows console keeps this on anyway, also for WSL |
| `--bracketed-paste` | heals | heals | leaks | Pasted text arrives wrapped in `ESC [ 200 ~` |
| `--app-keypad` | leaks | leaks | leaks | The number pad sends escape sequences |
| `--modify-other-keys` | leaks | leaks | leaks | Ctrl+C and others arrive as escape sequences |
| `--win32-input` | leaks | breaks | no effect | Keys arrive as Windows key records. In WSL, Enter, Backspace and Ctrl+C stop working |
| `--sync-output` | leaks | leaks | leaks | The terminal holds back output until it gives up waiting. How long that takes depends on the terminal |
| `--insert-mode` | leaks | leaks | leaks | Programs that overwrite text push it to the right instead |
| `--newline-mode` | leaks | breaks | leaks | Enter sends CR LF. In WSL, every Enter also submits an empty line |
| `--origin-mode` | breaks | breaks | breaks | The cursor jumps to the top, so nu prints over earlier output. After that, cursor positions count from the scroll region |
| `--cursor-shape` | leaks | leaks | leaks | The cursor stays a blinking underline |
| `--no-quick-edit` | - | - | leaks | The mouse doesn't select text |
| `--code-page` | - | - | leaks | Programs that write UTF-8 print garbage |
| `--hide-cursor` | heals | heals | heals | |
| `--colors`, `--invisible` | heals | heals | heals | |
| `--title` | heals | heals | heals | |
| `--app-cursor` | heals | heals | heals | |
| `--open-osc`, `--open-dcs` | heals | heals | heals | |
| `--no-vt-output` | - | - | heals | |

`--cursor-home`, `--stray-output`, `--invalid-utf8` and `--no-newline` leave nothing behind for nu to repair. The prompt still starts on its own line after `--no-newline`.

`--late` can hit a prompt that is already waiting for input, which is harder to repair. `--late --stray-output` on macOS prints in the middle of the line you are typing, and reedline doesn't redraw it. `--late --vt-input` on Windows breaks the prompt even with reedline#1377.

Not every leak is a bug. `stty -echo` has to keep working, so a shell can't undo every mode change. bash restores the tty mode only after a program crashes. `misbehave --raw --crash` in bash leaves Ctrl+C working, and in nu it doesn't.

## Running the tests again

Two Nushell scripts in `scripts` check the results in this README. Run them after a change to nushell or reedline, and build `misbehave` first with `cargo build`.

### scripts/sweep.nu

This runs every flag in the table above against nu, in the terminal you start it from:

```nu
nu scripts/sweep.nu                                          # every flag for this OS
nu scripts/sweep.nu raw mouse                                # only these
nu scripts/sweep.nu --nu-path ~/src/nushell/target/debug/nu  # test another nu
nu -c "source scripts/sweep.nu; main | where changed"        # list only the differences
```

Leave the first `--` off each flag, or nu takes it for a flag of the script.

The whole table takes a few seconds. The script starts nu, damages the terminal, lets nu show its next prompt, and then asks the terminal and `misbehave --status` what is still wrong. The result is a table with the README's verdict, the new one, and whether they disagree:

- **heals** means nothing was left after the prompt.
- **stays** means the damage was still there. The README calls that **breaks** or **leaks**.
- **can't tell** means the terminal has no way to report this damage. Some terminals answer fewer questions than others.

This mode doesn't press keys or look at the screen, so it can't tell **breaks** from **leaks**, and it misses damage that only shows on the screen. That's why it always reports `--no-output-processing` as changed on Windows.

Your terminal gets every kind of damage while this runs, and is repaired at the end. The window title ends up empty. If something does go wrong, see [Getting your terminal back](#getting-your-terminal-back). What the terminal answered is in `target/sweep.jsonl`.

### scripts/sweep.nu --rex

If you have the [Rex](https://www.superlogical.com/rex/docs) terminal, `--rex` checks more. It starts nu in a fresh pane for each flag and uses it the way a person would at the next prompt. It edits a line, types one longer than the window, prints a tab and a table, and presses Ctrl+C on a half typed line and on a running program. It works in a Rex session of its own and removes it at the end.

```nu
nu scripts/sweep.nu --rex
nu scripts/sweep.nu --rex kitty-keys
nu scripts/sweep.nu --rex "late=1500 --stray-output"   # any misbehave command line
```

Each flag takes 10 seconds or more, so the whole table takes several minutes. The script compares each run with one that had no damage, and gives the same verdicts as the README:

- **breaks** means the screen differs.
- **leaks** means the screen is the same, but the terminal or `misbehave --status` reports another mode.
- **heals** means neither differs.

If a verdict surprises you, add `--save-to some-folder` and look at the captured screens. `exit-code_0.txt` is the run without damage. The script can't see the window title or the mouse pointer.

Rex can also reach another machine with `--server`, which turns on `--rex` by itself. Paths are paths on that machine:

```nu
(nu scripts/sweep.nu --server my-windows-host --pause 600ms
    --nu-path 'C:\nu\nu.exe' --misbehave-dir 'C:\misbehave\target\debug')

# Linux in WSL on that host
(nu scripts/sweep.nu --server my-windows-host --pause 700ms --wrapper "wsl.exe -d Ubuntu --"
    --nu-path /home/me/nu --misbehave-dir /home/me/misbehave/target/debug)
```

To add a flag to either mode, add a row to the table. The script reads its flags from there.

### scripts/console-mode.nu

This checks the Windows console mode between two programs with no prompt in between, which covers the nushell#19809 results below. Run it in a console window, with the nu you want to test:

```nu
C:\nu\nu.exe --no-config-file scripts/console-mode.nu
```

Every row must say `ok: true`.

## Testing the gopass fix on Windows

[nushell/nushell#19775](https://github.com/nushell/nushell/issues/19775) is a prompt that ignores Enter after `gopass` exits. The readline library in gopass turns on `ENABLE_VIRTUAL_TERMINAL_INPUT` and never turns it off. `misbehave --vt-input` leaves the same flag on.

[nushell/reedline#1377](https://github.com/nushell/reedline/pull/1377) clears the flag at the start of each prompt. Both columns were tested on 2026-12-11 with nushell 35d699790 on Windows, built once as it is and once with the PR at 81d1858d. `scripts/sweep.nu` gave the same result for every other flag in both builds. Run these in nu on Windows:

| Run | Without the PR | With the PR |
| --- | --- | --- |
| `misbehave --vt-input`, then type `hello` and press Left, Backspace and Enter | `hello[D^?`, and Enter does nothing | the keys work |
| `misbehave --vt-input`, then `misbehave --status; null` at the next prompt | you can't run it | no `VIRTUAL_TERMINAL_INPUT` |
| `misbehave --vt-input; misbehave --status; null` | `VIRTUAL_TERMINAL_INPUT` | the same, since no prompt ran in between |
| `misbehave --vt-input; input listen --types [key]`, then press Left | a `[` key | the same, since no prompt ran in between |
| `misbehave --late=3000 --vt-input`, then wait 3 seconds and type | stuck | stuck, since the prompt had already started |

[nushell/nushell#19809](https://github.com/nushell/nushell/pull/19809) removes the input half of `enable_vt_processing`, which did nothing, and keeps the output half. Nothing should change. These are the results without the PR, and a build with it must match:

| Run | Expected |
| --- | --- |
| `misbehave --restore; print hello; misbehave --status; null` | no `VIRTUAL_TERMINAL_INPUT` |
| `misbehave --no-vt-output; misbehave --status; null` | no `VIRTUAL_TERMINAL_PROCESSING` |
| `misbehave --no-vt-output; print hello; misbehave --status; null` | `VIRTUAL_TERMINAL_PROCESSING` is back, because `print` turned it on |

The `; null` matters. Nu sends the last command of a line through its `display_output` hook, and that turns escape sequence output on while `misbehave` is still starting. Without `; null`, `--status` reports the repaired mode. cmd hides damage too, because it resets the output mode after every program.

## Adding a flag

A flag that only writes bytes is one `print(...)` entry in `src/tricks.rs`, with the bytes that undo it. A flag that changes the tty or console mode goes in `src/unix.rs` or `src/windows.rs`, and `restore_mode` there has to undo it.
