#!/usr/bin/env nu
# Breaks a real terminal with each `misbehave` flag, uses nu at the next prompt, and compares the
# result with the table in README.md.
#
#   nu scripts/sweep.nu                              every flag in the table for this OS
#   nu scripts/sweep.nu raw mouse                    only these
#   nu scripts/sweep.nu "late=1500 --stray-output"   any misbehave command line
#
# It drives the Rex terminal through the `rex` command, in a session of its own that it removes
# afterwards. Leave the first `--` off each flag, or nu takes it for a flag of this script.

const README = path self ../README.md
const BUILD_DIR = path self ../target/debug

# Questions for the terminal about the modes a flag can leave on. The text is typed into nu, so the
# escapes stay as they are here. `$p` asks about one mode, `$q` about a setting.
const QUESTIONS = [
  '\e[?1049$p' # alternate screen
  '\e[?25$p' # cursor visible
  '\eP$q q\e\\' # cursor shape
  '\eP$qr\e\\' # scroll region
  '\e[?69$p' # side margins
  '\e[?6$p' # origin mode
  '\e[?7$p' # line wrapping
  '\e[4$p' # insert mode
  '\e[20$p' # newline mode
  '\e[?2026$p' # synchronized output
  '\eP$qm\e\\' # colors and text style
  '\e[?5$p' # reversed screen
  '\e]11;?\e\\' # default background color
  '\e[?1003$p' # mouse reporting
  '\e[?1004$p' # focus events
  '\e[?2004$p' # bracketed paste
  '\e[?1$p' # application cursor keys
  '\e[?66$p' # application keypad
  '\e[?u' # kitty keyboard flags
  '\e[?4m' # modifyOtherKeys
  '\e[?9001$p' # Windows key records
]

# The last question. Every terminal answers it, so one that doesn't know the others can't hang the
# sweep. A cursor position request won't do: Windows turns the answer into an F3 key press.
const LAST_QUESTION = '\e[c'
# How Rex's answer to it ends. `c` alone can also be part of a color.
const LAST_ANSWER = '22c'

# These change the whole screen, but a capture has only the text and its styles.
const VISIBLE_LEAKS = [palette reverse-screen]

# Run the sweep and return one row per flag.
def main [
  ...cases: string # flags to test, without the first `--`; every flag in the README when left out
  --nu-path: string # nu to test; the one running this script when left out
  --misbehave-dir: string # folder with the misbehave binary; target/debug when left out
  --wrapper: string # command to start nu with, split on spaces, such as "wsl.exe -d Ubuntu --"
  --server: string # Rex host to run on; this machine when left out
  --pause: duration = 400ms # wait after each Enter; raise it for a slow host
  --save-to: path # keep the screen captures in this folder
]: nothing -> table {
  if (which rex | is-empty) {
    error make {msg: "sweep.nu needs the `rex` command from the Rex terminal"}
  }
  if $server != null and ($nu_path == null or $misbehave_dir == null) {
    error make {msg: "--server also needs --nu-path and --misbehave-dir, as paths on that host"}
  }

  let wrap = if $wrapper == null { [] } else { $wrapper | split row " " }
  let host = if $server == null { [] } else { [--server $server] }
  let session = ^rex ...$host new misbehave-sweep --json --keep-open | from json | get session_id
  let setup = {
    rex: [...$host]
    session: $session
    shell: [...$wrap ($nu_path | default $nu.current-exe) --no-config-file --no-history]
    misbehave_dir: ($misbehave_dir | default $BUILD_DIR)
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
  let questions = $"($QUESTIONS | str join)($LAST_QUESTION)"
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
