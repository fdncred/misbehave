#!/usr/bin/env nu
# Runs each `misbehave` flag against nu, and compares the result with the table in README.md.
#
#   nu scripts/sweep.nu              every flag in the table for this OS
#   nu scripts/sweep.nu raw mouse    only these
#   nu scripts/sweep.nu --rex        also press keys and look at the screen, which needs Rex
#
# Without `--rex` this runs in the terminal you start it from and needs nothing else. It starts nu,
# and a `pre_prompt` hook there submits one command per prompt, so the damage has to get past a
# real prompt. Then it asks the terminal which modes are still on.
#
# Leave the first `--` off each flag, or nu takes it for a flag of this script.

const README = path self ../README.md
const BUILD_DIR = path self ../target/debug
const SCRIPT = path self
# What each probe saw. Every run overwrites it.
const RESULTS = path self ../target/sweep.jsonl

# Questions for the terminal about the modes a flag can leave on. `$p` asks about one mode, `$q`
# about a setting.
const QUESTIONS = [
  "\e[?1049$p" # alternate screen
  "\e[?25$p" # cursor visible
  "\eP$q q\e\\" # cursor shape
  "\eP$qr\e\\" # scroll region
  "\e[?69$p" # side margins
  "\e[?6$p" # origin mode
  "\e[?7$p" # line wrapping
  "\e[4$p" # insert mode
  "\e[20$p" # newline mode
  "\e[?2026$p" # synchronized output
  "\eP$qm\e\\" # colors and text style
  "\e[?5$p" # reversed screen
  "\e]11;?\e\\" # default background color
  "\e[?1003$p" # mouse reporting
  "\e[?1004$p" # focus events
  "\e[?2004$p" # bracketed paste
  "\e[?1$p" # application cursor keys
  "\e[?66$p" # application keypad
  "\e[?u" # kitty keyboard flags
  "\e[?4m" # modifyOtherKeys
  "\e[?9001$p" # Windows key records
  # Last, "are you working?". Every terminal answers `ESC [ 0 n`, so one that doesn't know the
  # other questions can't hang the script. No other answer has an `n` in it.
  "\e[5n"
]
const LAST_ANSWER = "n"

# These change the whole screen, but a capture has only the text and its styles.
const VISIBLE_LEAKS = [palette reverse-screen]

# Run the sweep and return one row per flag.
def main [
  ...cases: string # flags to test, without the first `--`; every flag in the README when left out
  --nu-path: string # nu to test; the one running this script when left out
  --misbehave-dir: string # folder with the misbehave binary; target/debug when left out
  --rex # drive a Rex terminal instead of using this one
  --server: string # Rex host to run on instead of this machine; turns on --rex
  --wrapper: string # with --rex, command to start nu with, such as "wsl.exe -d Ubuntu --"
  --pause: duration = 400ms # with --rex, wait after each Enter; raise it for a slow host
  --save-to: path # with --rex, keep the screen captures in this folder
]: nothing -> table {
  if $server != null and ($nu_path == null or $misbehave_dir == null) {
    error make {msg: "--server also needs --nu-path and --misbehave-dir, as paths on that host"}
  }
  let nu_path = $nu_path | default $nu.current-exe
  let misbehave_dir = $misbehave_dir | default $BUILD_DIR
  if $rex or $server != null {
    (sweep-rex $cases $nu_path $misbehave_dir
      --server $server --wrapper $wrapper --pause $pause --save-to $save_to)
  } else if $wrapper != null or $save_to != null {
    error make {msg: "--wrapper and --save-to need --rex"}
  } else {
    sweep-here $cases $nu_path $misbehave_dir
  }
}

# Test in the terminal this script runs in.
def sweep-here [cases: list<string>, nu_path: string, misbehave_dir: string]: nothing -> table {
  if not ((is-terminal --stdin) and (is-terminal --stdout)) {
    error make {
      msg: "sweep.nu needs a terminal to test in, so its output can't be piped"
      help: 'to work with the result, use: nu -c "source scripts/sweep.nu; main | where changed"'
    }
  }
  if ($cases | any { $in =~ 'late' }) {
    error make {msg: "--late needs --rex, since no prompt here stays open long enough"}
  }
  let path = $env.PATH | prepend $misbehave_dir
  if (with-env {PATH: $path} { which misbehave } | is-empty) {
    error make {msg: $"there is no misbehave in ($misbehave_dir); run `cargo build` first, or use --misbehave-dir"}
  }
  let expected = read-table $nu.os-info.name
  let cases = if ($cases | is-empty) { $expected | columns } else { $cases }

  # Each list item is one prompt. `probe` right after the damage shows whether this terminal can
  # tell at all, and `probe` after a prompt shows whether nu repaired it.
  let plan = ["exit-code 0" ...$cases] | each {|case|
    [
      "misbehave --restore"
      $"misbehave --($case); probe"
      "misbehave --restore"
      $"misbehave --($case)"
      "probe"
    ]
  } | flatten

  let size = term size
  let unix = $nu.os-info.family == "unix"
  let tty_mode = if $unix { ^stty -g }
  mkdir ($RESULTS | path dirname)
  "" | save --force $RESULTS
  let seen = try {
    with-env {
      PATH: $path
      MISBEHAVE_DIR: $misbehave_dir
      MISBEHAVE_PLAN: ($plan | to json --raw)
      MISBEHAVE_SIZE: $"($size.rows) ($size.columns)"
    } {
      ^$nu_path --no-config-file --no-history --execute $"source ($SCRIPT | to nuon --raw-strings); walk"
      ^misbehave --restore
    }
    open --raw $RESULTS | lines | each { from json } | window 2 --stride 2
  } finally {
    # `misbehave --restore` can't know the mode and size from before. `ignore` takes the result of
    # `try`, which `stty` would otherwise get as its input instead of the terminal.
    ignore
    if $unix { ^stty $tty_mode; ^stty rows $size.rows cols $size.columns }
  }
  if ($seen | length) != ($cases | length) + 1 {
    error make {msg: $"nu stopped after ($seen | length) of ($cases | length) flags"}
  }
  let healthy = $seen.0.1
  $cases | zip ($seen | skip 1) | each {|row|
    let now = if $row.1.0 == $healthy {
      "can't tell"
    } else if $row.1.1 == $healthy {
      "heals"
    } else {
      "stays"
    }
    let readme = $expected | get --optional $row.0
    let damaged = $readme in [breaks leaks]
    {
      flag: $"--($row.0)"
      readme: $readme
      now: $now
      changed: ($readme != null and (($now == "heals" and $damaged) or ($now == "stays" and not $damaged)))
    }
  }
}

# In the nu under test: submit the plan, one command per prompt, then exit.
def --env walk []: nothing -> nothing {
  # PATH is set here because a program started from `nu -c` on Windows doesn't always get the PATH
  # its parent set.
  $env.PATH = $env.PATH | prepend $env.MISBEHAVE_DIR
  $env.PROMPT_COMMAND = {|| "sweep" }
  $env.PROMPT_COMMAND_RIGHT = {|| "" }
  $env.MISBEHAVE_STEPS = $env.MISBEHAVE_PLAN | from json | append "exit"
  $env.config.show_banner = false
  $env.config.hooks.pre_prompt = [{||
    let step = $env.MISBEHAVE_STEPS | first
    $env.MISBEHAVE_STEPS = $env.MISBEHAVE_STEPS | skip 1
    commandline edit --replace --accept $step
  }]
}

# In the nu under test: save what the tty and the terminal say about their modes.
def probe []: nothing -> nothing {
  # First, before anything else can change the mode.
  let status = ^misbehave --status
  # With either of these off, the Windows console prints the questions as text and never answers.
  let deaf = $nu.os-info.name == "windows" and (
    [PROCESSED_OUTPUT VIRTUAL_TERMINAL_PROCESSING] | any {|mode| $status !~ $mode }
  )
  let answers = if $deaf { "none" } else { try {
    term query ($QUESTIONS | str join) --terminator $LAST_ANSWER --keep | encode hex
  } catch {
    # `--nonblocking` makes the read fail while the answers are still on their way. Read them now,
    # or the next probe gets them instead of its own.
    ^misbehave --restore
    term query "" --terminator $LAST_ANSWER | ignore
    "none"
  } }
  # `--zero-size` is the one flag that `misbehave --restore` can't undo.
  if $nu.os-info.family == "unix" {
    let size = $env.MISBEHAVE_SIZE | split row " "
    ^stty rows $size.0 cols $size.1
  }
  {status: $status, answers: $answers} | to json --raw | $"($in)\n" | save --append $RESULTS
}

# Test in a Rex terminal, which can press keys and see the screen.
def sweep-rex [
  cases: list<string>
  nu_path: string
  misbehave_dir: string
  --server: string
  --wrapper: string
  --pause: duration
  --save-to: path
]: nothing -> table {
  if (which rex | is-empty) {
    error make {msg: "--rex needs the `rex` command from the Rex terminal"}
  }
  let wrap = if $wrapper == null { [] } else { $wrapper | split row " " }
  let host = if $server == null { [] } else { [--server $server] }
  let session = ^rex ...$host new misbehave-sweep --json --keep-open | from json | get session_id
  let setup = {
    rex: [...$host]
    session: $session
    shell: [...$wrap $nu_path --no-config-file --no-history]
    misbehave_dir: $misbehave_dir
    pause: $pause
    save_to: $save_to
  }
  if $save_to != null { mkdir $save_to }

  try {
    let healthy = observe $setup "exit-code 0"
    if $healthy.answers == null {
      error make {msg: $"nu did not behave even without damage, so there is nothing to compare with:\n($healthy.screen)"}
    }
    let os = $healthy.screen | parse --regex 'os=(?<name>\w+)' | get 0.name
    let expected = read-table $os
    let cases = if ($cases | is-empty) { $expected | columns } else { $cases }

    $cases | enumerate | each {|case|
      print --stderr $"($case.index + 1)/($cases | length) ($case.item)"
      let seen = observe $setup $case.item --healthy $healthy
      let now = if $seen.answers == null {
        "breaks"
      } else if $seen.answers == $healthy.answers {
        "heals"
      } else if $case.item in $VISIBLE_LEAKS {
        "breaks"
      } else {
        "leaks"
      }
      let readme = $expected | get --optional $case.item
      {flag: $"--($case.item)", readme: $readme, now: $now, changed: ($readme != null and $readme != $now)}
    }
  } finally {
    ^rex ...$host session kill $session
  }
}

# The README's verdict for each flag on this OS, as a record. "no effect" counts as "heals", since
# both look like a terminal that was never damaged.
def read-table [os: string]: nothing -> record {
  let rows = open --raw $README
    | lines
    | where $it starts-with "| `--"
    | each { split row "|" | str trim }
  let column = match $os { macos => 2, linux => 3, windows => 4 }
  $rows
  | each {|row|
    let verdict = $row | get $column | str replace "no effect" "heals"
    $row.1 | parse --regex '`--(?<flag>[a-z0-9-]+)`' | insert verdict $verdict
  }
  | flatten
  | where verdict != "-"
  | reduce --fold {} {|row all| $all | insert $row.flag $row.verdict }
}

# Damage one terminal, use nu in it, and return what the screen shows.
#
# `answers` is what the tty and the terminal say about their modes afterwards. It is null when the
# screen already differs from the healthy one: nu may not be able to run anything by then.
def observe [setup: record, case: string, --healthy: record]: nothing -> record {
  let rex = $setup.rex
  let pane = ^rex ...$rex run --session $setup.session --focus=false --shell=none --json -- ...$setup.shell
    | from json
    | get block_ids.0
  let target = [--session $setup.session --block $pane]
  let type = {|text: string| ^rex ...$rex send ...$target $text; sleep 100ms }
  let press = {|...keys: string| ^rex ...$rex send-key ...$target ...$keys; sleep 150ms }
  let enter = {|text: string| do $type $text; ^rex ...$rex send-key ...$target enter; sleep $setup.pause }
  let capture = {||
    sleep $setup.pause
    let screen = ^rex ...$rex capture ...$target --trim --format=vt
      | lines
      # The damage command itself is the one line that is meant to differ.
      | each {|line| if $line =~ 'misbehave.*--' { "misbehave" } else { $line } }
      # The tty echoes Ctrl+C as ^C. Losing that is a leak, which `--status` reports.
      | str replace "^C" ""
      | str join "\n"
    if $setup.save_to != null {
      $screen | save --force ($setup.save_to | path join $"($case | str replace --all --regex '[^\w-]+' '_').txt")
    }
    $screen
  }

  # A slow host needs a moment to start nu.
  sleep ($setup.pause * 4)
  # Typed into nu, so it needs its escapes back.
  let questions = $QUESTIONS | str join | str replace --all '\' '\\' | str replace --all "\e" '\e'
  do $enter ([
    '$env.PROMPT_COMMAND = {|| "nu"}; $env.PROMPT_COMMAND_RIGHT = {|| ""}; '
    $'$env.PATH = [($setup.misbehave_dir | to nuon --raw-strings) ...$env.PATH]; '
    $'def answers [] { term query "($questions)" --terminator "($LAST_ANSWER)" --keep | decode latin1 | str replace --all "\e" ESC }'
  ] | str join)
  do $enter "clear"
  do $enter 'print $"os=($nu.os-info.name)"'
  do $enter $"misbehave --($case)"

  # Editing: Left, Right and Backspace must act as keys.
  do $type "print okk"
  # A late flag hits while the line is half typed.
  let late = $case | parse --regex 'late=(?<ms>\d+)' | get --optional 0.ms
  if $late != null { sleep ($"($late)ms" | into duration) }
  do $press left right backspace enter
  sleep $setup.pause
  # A line longer than the window, so reedline has to wrap and redraw it.
  do $type $"print ('' | fill --character x --width 130)"
  do $press left left enter
  do $enter 'print "a\tb"'
  do $enter "[[a b]; [1 2]]"
  # Ctrl+C must drop a half typed line, and stop a running program.
  do $type "print dropped"
  do $press ctrl+c
  do $enter '^$nu.current-exe --no-config-file --commands "sleep 6sec"'
  sleep 1sec
  do $press ctrl+c
  do $enter "print done"

  let screen = do $capture
  let same = $healthy == null or $screen == $healthy.screen
  let answers = if $same {
    # `null` keeps `misbehave` off the end of the line. Nu's display hook runs alongside the last
    # command, and it turns escape sequence output back on before `--status` can read the mode.
    do $enter "misbehave --status; null"
    do $enter "answers"
    do $capture | str replace $screen ""
  }
  ^rex ...$rex block close --session $setup.session $pane
  {screen: $screen, answers: $answers}
}
