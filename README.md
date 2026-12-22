<div align="center">

<img src="docs/icon.png" width="128" alt="Titan's icon: a blue rocket">

# Titan

**A light, good-looking system monitor for your Mac.**<br>
See what is using your memory, processor, disk and network, and stop it in one click.

Version 1.5 · macOS 13 or later · Apple silicon · Built with Rust

[**Download for Mac**](https://github.com/CassimClick/titan-system-monitor/raw/main/download/Titan-1.5.dmg) · [Features](#features) · [Install](#install) · [Build it yourself](#build-it-yourself) · [What's new](CHANGELOG.md)

<img src="docs/screenshots/hero.png" alt="Titan's window with its menu bar panel open in front of it">

</div>

## In your menu bar

Titan keeps one live reading in the menu bar. Click it for the whole picture: memory, processor, storage, temperature, network speed and the hungriest apps. You can quit an app right there.

It opens over full screen apps too. Click the pin to keep it open and on top while you work in something else.

<img src="docs/screenshots/menu-bar.png" alt="The menu bar panel in a dark and a light theme">

Right-click the icon to choose what it shows: memory, processor, both, temperature, or only the icon.

## Features

- **Everything at a glance.** Memory, processor, temperature, storage and network sit at the top, with your apps below them, sorted by what they use.
- **Ten minutes of history.** Each reading has its own page with a chart, so you can see what happened before things slowed down.
- **Real app totals.** Helper processes are counted with the app they belong to, so a browser with 20 processes shows up as one browser.
- **A Force Quit that lasts.** Titan closes every part of an app and switches off the background job that would reopen it, until you next log in. Parts of macOS are protected.
- **Every drive.** Your Mac's own disk, USB drives, memory cards, disk images and network drives appear as you connect them.
- **Control what starts with your Mac.** Add or remove the apps that open at login, and switch off background helpers you do not need.
- **A clean uninstaller.** See an app's data, caches, settings and startup entries before you remove it. Titan asks first, then deletes everything for good.
- **Your style.** Four themes, each in light and dark, a slider for how see-through the windows are, and your choice of logo. You can also upload your own PNG.
- **Easy on your Mac.** The app is under 7 MB. It needs no administrator password to read your Mac's sensors.

## Screenshots

|  |  |
|:---:|:---:|
| <img src="docs/screenshots/glass-dark.png" alt="The Glass theme in dark mode"><br>**Glass**, dark | <img src="docs/screenshots/glass-light.png" alt="The Glass theme in light mode"><br>**Glass**, light |
| <img src="docs/screenshots/memory.png" alt="The Memory page, Amber theme"><br>**Memory**, in Amber | <img src="docs/screenshots/storage.png" alt="The Storage page, Ocean theme"><br>**Storage**, in Ocean |
| <img src="docs/screenshots/force.png" alt="The Force Quit question"><br>**Force Quit** asks first | <img src="docs/screenshots/uninstall.png" alt="The Uninstaller with the files an app left behind"><br>**Uninstaller** |
| <img src="docs/screenshots/startup.png" alt="The Startup page, with apps that open at login and background helpers"><br>**Startup**, in Ocean | <img src="docs/screenshots/settings.png" alt="The Settings page"><br>**Settings** |
| <img src="docs/screenshots/light.png" alt="The Overview page in light mode"><br>**Light mode**, in Dusk | <img src="docs/screenshots/network.png" alt="The Network page with download and upload speeds"><br>**Network**, in Dusk |

<sub>The screenshots use sample apps and drives.</sub>

## Install

You need a Mac with Apple silicon (M1 or newer) and macOS 13 or later. Titan has been tested on macOS 15.

1. Download [**Titan-1.5.dmg**](https://github.com/CassimClick/titan-system-monitor/raw/main/download/Titan-1.5.dmg) (2.7 MB).
2. Open it and drag **Titan** onto **Applications**.
3. Open Titan from Applications.

### The first time you open it

Titan is not registered with Apple yet, so macOS says it could not verify the app. You only need to allow it once:

1. Click **Done** in the message, not **Move to Trash**.
2. Open **System Settings > Privacy & Security**.
3. Scroll down to the line about Titan and click **Open Anyway**.

## Good to know

- **Force Quit loses unsaved work,** and also closes programs the app started, such as a server you started from Terminal.
- **Titan starts with your Mac** and waits in the menu bar without opening a window. Switch that off on the Startup page if you prefer.
- **Startup changes count from your next login.** Some apps keep their own startup switch, which you find in **System Settings > General > Login Items**.
- **Uninstalling cannot be undone.** The app and its files are deleted, not moved to the Trash. Untick anything you want to keep. For some apps macOS asks for your password, which Titan never sees.
- **What the uninstaller leaves alone:** documents you made, folders that other apps share, and hidden folders in your home folder. macOS also keeps a tiny marker file for some apps that only it can remove.
- **Your data stays on your Mac.** Titan reads your Mac's own sensors and sends nothing anywhere. Your choices are kept in `~/Library/Application Support/com.titan.systemmonitor`.

## Build it yourself

You need [Rust](https://rustup.rs) and Apple's command line tools (`xcode-select --install`).

```sh
git clone https://github.com/CassimClick/titan-system-monitor.git
cd titan-system-monitor
./scripts/build.sh             # makes build/Titan.app
./scripts/build.sh --install   # also copies it to Applications
./scripts/build.sh --dmg       # also makes the disk image to share
cargo test                     # runs the tests
```

<details>
<summary><b>Where things are in the code</b></summary>

| Path | What it does |
|---|---|
| `src/sampler.rs` | Takes the readings on a background thread |
| `src/procs.rs` | Reads processes and groups helpers under their app |
| `src/apps.rs`, `src/jobs.rs` | Quit and Force Quit, and the background jobs that reopen apps |
| `src/startup.rs` | What opens at login, and Titan's own place there |
| `src/uninstall.rs` | Finds an app's files |
| `src/erase.rs` | Deletes them for good, with the checks that protect everything else |
| `src/drives.rs` | Lists the drives |
| `src/tray.rs`, `src/windows.rs`, `src/panel.rs` | The menu bar icon, the window and the panel |
| `src/settings.rs`, `src/logo.rs` | Saved choices and the logo |
| `src/selftest.rs` | Drives and photographs the interface, only with `--features selftest` |
| `ui/` | The interface in plain HTML, CSS and JavaScript. Theme colours are in `ui/themes.css` |
| `scripts/` | Building, icons, the disk image and the licence list |

The version number is set in `Cargo.toml` only.

</details>

## Credits

Developed by **Cassim Mushi**. © 2026 Cassim Mushi.

Built with [Tauri](https://tauri.app) and [macmon](https://github.com/vladkens/macmon). The licences of all the open-source software inside Titan come with the app, in `Titan.app/Contents/Resources/Licenses.txt`.
