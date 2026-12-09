# Awake

Awake is a small macOS menu bar app that keeps your Mac awake, so long-running jobs such as coding agents, builds and downloads keep going. It is written in Rust, and the release binary is about 1.6 MB.

## Features

- Keep awake indefinitely, or for 15 minutes, 30 minutes, or 1, 2, 4 or 8 hours.
- Custom timers accept minutes (`90`), hours and minutes (`1h30m`) or a clock time (`18:30`).
- The menu bar shows the time left, and a notification appears when a timer ends.
- By default the display may sleep while the system stays awake. Turn on "Keep display on" to keep the screen lit as well.
- Lid-closed mode keeps the Mac running with the lid shut, including on battery.
- Start at login.

## Install

You need Rust (`rustup`) and the Xcode command line tools.

```sh
./scripts/bundle.sh --install
open ~/Applications/Awake.app
```

The script builds `target/release/Awake.app`, signs it ad hoc and copies it to `~/Applications`. Awake has no Dock icon. Look for the coffee cup in the menu bar: it is outlined when off and filled with steam when on. If you use a menu bar manager such as Hidden Bar or Bartender, the icon may start out hidden.

## How it works

Normal mode takes an IOKit power assertion (`PreventUserIdleSystemSleep`, or `PreventUserIdleDisplaySleep` when "Keep display on" is set), the same mechanism `caffeinate` uses. macOS releases the assertion when the process exits, so a crash or force quit never leaves the Mac stuck awake. `pmset -g assertions` lists the assertion while it is active.

### Lid-closed mode

A power assertion cannot stop a Mac on battery from sleeping when the lid closes. Lid-closed mode runs `pmset -a disablesleep 1` while a session is active and `pmset -a disablesleep 0` when it ends.

`pmset` needs root. The first time you turn the mode on, Awake asks for your administrator password once and installs `/etc/sudoers.d/awake`, which allows exactly these two commands without a password:

```
<you> ALL=(root) NOPASSWD: /usr/bin/pmset -a disablesleep 1, /usr/bin/pmset -a disablesleep 0
```

Awake needs this rule because a timer can end while the lid is closed, when nobody can answer a password prompt. `visudo` checks the file before it is installed.

The setting only applies while Awake keeps the Mac awake. Awake turns sleep back on when the session ends, when the timer runs out, when you quit, and on `SIGTERM` or `SIGINT`. If Awake is killed with `SIGKILL` while the mode is on, the next launch turns sleep back on.

A Mac in a bag with the lid shut and sleep disabled can get hot.

To remove the permission:

```sh
sudo rm /etc/sudoers.d/awake
```

If sleep ever stays disabled, run `sudo pmset -a disablesleep 0`. `pmset -g | grep SleepDisabled` shows the current value.

## Without Awake

For one-off jobs, the built-in `caffeinate` command does the same thing as normal mode:

```sh
caffeinate -i -t 7200        # 2 hours
caffeinate -i -w <pid>       # until a process exits
caffeinate -i claude ...     # for as long as a command runs
```

## Development

```sh
cargo test     # includes a test that takes a real assertion and checks pmset sees it
cargo clippy --all-targets
cargo run
```

## License

MIT
