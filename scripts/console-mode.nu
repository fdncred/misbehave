#!/usr/bin/env nu
# Checks what nu does to the Windows console mode between external commands, for
# nushell/nushell#19809. Run it with the nu under test, in a console window:
#
#   C:\path\to\nu.exe --no-config-file scripts/console-mode.nu

const BUILD = path self ../target/debug/misbehave.exe

# Run each check and return one row per check.
def main [
  --misbehave: string # misbehave binary; target/debug when left out
]: nothing -> table {
  if $nu.os-info.name != "windows" {
    error make {msg: "console modes exist only on Windows"}
  }
  let misbehave = $misbehave | default $BUILD

  let checks = [
    [check flag expected setup];
    ["print leaves virtual terminal input off" VIRTUAL_TERMINAL_INPUT false {|| print "print" }]
    [
      "no prompt ran, so --vt-input is still on"
      VIRTUAL_TERMINAL_INPUT
      true
      {|| ^$misbehave --vt-input }
    ]
    [
      "nothing printed, so --no-vt-output is still in effect"
      VIRTUAL_TERMINAL_PROCESSING
      false
      {|| ^$misbehave --no-vt-output }
    ]
    [
      "print turns escape sequence output back on"
      VIRTUAL_TERMINAL_PROCESSING
      true
      {|| ^$misbehave --no-vt-output; print "print" }
    ]
  ]

  try {
    $checks | each {|row|
      ^$misbehave --restore
      do $row.setup
      let now = (^$misbehave --status) =~ $row.flag
      {check: $row.check, flag: $row.flag, expected: $row.expected, now: $now, ok: ($now == $row.expected)}
    }
  } finally {
    ^$misbehave --restore
  }
}
