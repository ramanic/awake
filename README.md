# Awake

Awake keeps your computer from sleeping, so coding agents, builds, downloads and other long jobs keep running. It sits in the menu bar or system tray, runs timers, and can keep the computer awake with the lid closed. It is a free, open-source alternative to apps like Amphetamine, written in Rust, with a download of about 1 MB.

It runs on macOS, Linux and Windows. The Linux and Windows versions are in beta: they build and pass their tests, but have not yet been tried on many desktops.

<p align="center">
  <img src="docs/menu.png" alt="The Awake menu on macOS with a 2 hour timer running" width="284">
</p>

On macOS the menu bar shows a moon when Awake is off and a sun with the time left when it is on: <img src="docs/menubar.png" alt="Sun icon with 2:00 left" height="20">

## Features

- Stay awake indefinitely, or for 15 minutes, 30 minutes, or 1, 2, 4 or 8 hours.
- Custom timers accept minutes (`90`), hours and minutes (`1h30m`) or a clock time (`18:30`).
- The time left shows next to the icon (in the tooltip on Windows), and a notification appears when the timer ends.
- The display may sleep while the system stays awake. Tick "Keep display on" to keep the screen lit as well.
- Lid-closed mode keeps a laptop running with the lid shut, including on battery.
- Start at login.
- Uses no CPU while idle. If Awake crashes in normal mode, the system lets the computer sleep again by itself.

## Install

Download the file for your system from the [latest release](../../releases/latest).

### macOS

1. Download `Awake-<version>-macos-universal.zip`. It runs on Apple Silicon and Intel Macs with macOS 12 or later.
2. Unzip it and drag `Awake.app` to your Applications folder.
3. Open Awake. Because the app is not notarized by Apple, macOS blocks the first launch. Open System Settings, go to Privacy & Security, and click "Open Anyway" next to the message about Awake. You can also run this once in Terminal:

   ```sh
   xattr -dr com.apple.quarantine /Applications/Awake.app
   ```

Awake has no Dock icon. Look for the moon in the menu bar. On a MacBook with a notch, or with a menu bar manager such as Hidden Bar or Bartender, the icon may be hidden at first.

### Linux (beta)

Awake needs a desktop with a system tray that supports AppIndicator: KDE Plasma, Cinnamon, XFCE, MATE, Budgie and Ubuntu's GNOME all do. Stock GNOME, for example on Fedora, needs the [AppIndicator extension](https://extensions.gnome.org/extension/615/appindicator-support/). It also needs systemd-logind, which almost every desktop distribution uses.

On Ubuntu, Debian and Linux Mint, install the `.deb`:

```sh
sudo apt install ./awake_<version>-1_amd64.deb
```

On other distributions, unpack `awake-<version>-linux-x86_64.tar.gz` and run `./awake`. It needs GTK 3, `libayatana-appindicator3` (or `libappindicator3`) and `zenity` or `kdialog` from your package manager.

### Windows (beta)

1. Download `Awake-<version>-windows-x86_64.zip` and unzip it somewhere permanent, for example `C:\Program Files\Awake` or your user folder.
2. Run `Awake.exe`. The app is not signed, so SmartScreen may warn you the first time. Click "More info", then "Run anyway".

Awake appears in the notification area of the taskbar. Windows may hide new icons behind the arrow at first; drag it onto the taskbar to keep it visible. Hover over the icon to see the time left.

## Lid-closed mode

Each system handles closing the lid differently, so lid-closed mode works differently on each.

### macOS

macOS sleeps when you close the lid on battery, whatever apps ask for. Lid-closed mode gets around this by running `pmset -a disablesleep 1` while Awake is on, and `pmset -a disablesleep 0` when it turns off.

`pmset` needs administrator rights. The first time you tick "Stay awake with lid closed", macOS asks for your password once, and Awake installs `/etc/sudoers.d/awake-<your user name>`. That file allows exactly these two commands without a password:

```
<you> ALL=(root) NOPASSWD: /usr/bin/pmset -a disablesleep 1, /usr/bin/pmset -a disablesleep 0
```

Awake needs this rule because a timer can end while the lid is closed, when nobody is there to type a password. `visudo` checks the file before it is installed.

Sleep comes back on when you turn Awake off, when the timer ends, when you quit, and when Awake receives `SIGTERM` or `SIGINT`. If Awake is force-killed while the mode is on, the next launch turns sleep back on. A Mac in a bag with the lid shut and sleep disabled can get hot.

To remove the permission, run `sudo rm /etc/sudoers.d/awake-$USER`. If sleep ever stays disabled, run `sudo pmset -a disablesleep 0`. `pmset -g | grep SleepDisabled` shows the current value.

### Linux

Awake takes a systemd-logind `handle-lid-switch` inhibitor lock while the mode is on. No password is needed, and logind drops the lock as soon as Awake exits, even after a crash. `systemd-inhibit --list` shows it. Some desktops handle the lid themselves instead of leaving it to logind; on those, set the lid action in the desktop's power settings.

### Windows

Awake sets the lid action of the active power plan to "Do nothing" while the mode is on and puts the old setting back afterwards. No administrator rights are needed. Awake saves the old setting first, so if it is killed while the mode is on, the next launch restores it. To check or fix the setting by hand, open Control Panel, Power Options, "Choose what closing the lid does".

## How it works

| | Normal mode | Keep display on |
|---|---|---|
| macOS | IOKit assertion `PreventUserIdleSystemSleep` (see `pmset -g assertions`) | `PreventUserIdleDisplaySleep` |
| Linux | logind `sleep` inhibitor (see `systemd-inhibit --list`) | Adds an `idle` inhibitor and asks the desktop's screen saver not to blank |
| Windows | Power request `SystemRequired` (see `powercfg /requests`) | Adds `DisplayRequired` |

On every system the operating system releases the request when Awake exits.

## Build from source

You need Rust (`rustup`).

- macOS: the Xcode command line tools. The universal release build also needs `rustup target add aarch64-apple-darwin x86_64-apple-darwin`.
- Linux: `libgtk-3-dev`, `libayatana-appindicator3-dev` and `libxdo-dev` (Debian and Ubuntu package names).
- Windows: the Visual Studio C++ build tools.

```sh
cargo build --release              # any system; the binary is target/release/awake
cargo test
./scripts/bundle.sh --install      # macOS: builds Awake.app and copies it to ~/Applications
./scripts/bundle.sh --release      # macOS: universal build, zipped for a release
```

Pushing a version tag such as `v0.2.0` makes GitHub Actions build the macOS, Linux and Windows downloads and attach them to the release.

## License

[MIT](LICENSE)
