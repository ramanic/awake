# Awake

Awake keeps your Mac from sleeping, so coding agents, builds, downloads and other long jobs keep running. It sits in the menu bar, runs timers, and can keep the Mac awake with the lid closed. It is a free, open-source alternative to apps like Amphetamine, written in Rust, with a 1 MB download.

<p align="center">
  <img src="docs/menu.png" alt="The Awake menu with a 2 hour timer running" width="290">
</p>

The menu bar shows a moon when Awake is off and a sun with the time left when it is on: <img src="docs/menubar.png" alt="Sun icon with 2:00 left" height="20">

## Features

- Keep awake indefinitely, or for 15 minutes, 30 minutes, or 1, 2, 4 or 8 hours.
- Custom timers accept minutes (`90`), hours and minutes (`1h30m`) or a clock time (`18:30`).
- The time left shows next to the icon, and a notification appears when the timer ends.
- The display may sleep while the system stays awake. Tick "Keep display on" to keep the screen lit as well.
- Lid-closed mode keeps the Mac running with the lid shut, including on battery.
- Start at login.
- Uses no CPU while idle. If Awake crashes, macOS lets the Mac sleep again by itself.

## Install

1. Download `Awake-<version>-macos-universal.zip` from the [latest release](../../releases/latest). It runs on Apple Silicon and Intel Macs with macOS 12 or later.
2. Unzip it and drag `Awake.app` to your Applications folder.
3. Open Awake. Because the app is not notarized by Apple, macOS blocks the first launch. Open System Settings, go to Privacy & Security, and click "Open Anyway" next to the message about Awake. You can also run this once in Terminal:

   ```sh
   xattr -dr com.apple.quarantine /Applications/Awake.app
   ```

Awake has no Dock icon. Look for the moon in the menu bar. On a MacBook with a notch, or with a menu bar manager such as Hidden Bar or Bartender, the icon may be hidden at first.

## Lid-closed mode

macOS sleeps when you close the lid on battery, whatever apps ask for. Lid-closed mode gets around this by running `pmset -a disablesleep 1` while Awake is on, and `pmset -a disablesleep 0` when it turns off.

`pmset` needs administrator rights. The first time you tick "Keep awake with lid closed", macOS asks for your password once, and Awake installs `/etc/sudoers.d/awake`. That file allows exactly these two commands without a password:

```
<you> ALL=(root) NOPASSWD: /usr/bin/pmset -a disablesleep 1, /usr/bin/pmset -a disablesleep 0
```

Awake needs this rule because a timer can end while the lid is closed, when nobody is there to type a password. `visudo` checks the file before it is installed.

Sleep comes back on when you turn Awake off, when the timer ends, when you quit, and when Awake receives `SIGTERM` or `SIGINT`. If Awake is force-killed while the mode is on, the next launch turns sleep back on. A Mac in a bag with the lid shut and sleep disabled can get hot.

To remove the permission, run `sudo rm /etc/sudoers.d/awake`. If sleep ever stays disabled, run `sudo pmset -a disablesleep 0`. `pmset -g | grep SleepDisabled` shows the current value.

## How it works

Awake takes an IOKit power assertion, `PreventUserIdleSystemSleep` or `PreventUserIdleDisplaySleep` when "Keep display on" is ticked. This is the same mechanism the built-in `caffeinate` command uses. macOS releases the assertion when the process exits. `pmset -g assertions` lists it while it is active.

For one-off jobs in a terminal, `caffeinate` does the same thing as Awake's normal mode:

```sh
caffeinate -i -t 7200        # 2 hours
caffeinate -i -w <pid>       # until a process exits
caffeinate -i claude ...     # for as long as a command runs
```

## Build from source

You need Rust (`rustup`) and the Xcode command line tools.

```sh
./scripts/bundle.sh --install    # builds Awake.app and copies it to ~/Applications
./scripts/bundle.sh --release    # universal build, zipped for a GitHub release
cargo test                       # includes a test that takes a real assertion and checks pmset sees it
```

## License

[MIT](LICENSE)
