# rustwin

A fast replacement for the Windows shell, written in Rust: a Windows 7–style
**start menu** and **taskbar**, file manager (**Explorer**), **Task Manager** and
**Disk Usage** analyser. On macOS they run alongside Finder and the Dock as a quick launcher, a
second file manager, a process viewer and a disk space map. Everything is
drawn on the GPU with [egui](https://github.com/emilk/egui), with no WebView. On
macOS, Explorer uses the system font, your accent colour, native right-click
menus and the menu bar.

<p align="center">
  <img src="docs/screenshots/start-menu.png" alt="The rustwin start menu" width="300">
  &nbsp;
  <img src="docs/screenshots/explorer-pictures.png" alt="rustwin Explorer showing picture thumbnails" width="520">
</p>

**[Download](../../releases)** · **[User manual](docs/manual.md)** · **[💖 Sponsor](https://github.com/sponsors/Sepiidae)**

## What's in it

### Start menu

Open it from the round **Start button**, with **Alt+Space** (Option+Space on
macOS), or by running it again. On macOS it stays in the Dock while running, and
clicking its Dock icon opens the menu. Type to search fuzzily (`vsc` finds *Visual
Studio Code*), pin your favourites, and reach your folders from the right side.
**All Programs** shows apps in their folders (Utilities, vendor folders,
your own), so organizing Applications or the Windows Start Menu folder
organizes the menu; search ignores folders.

<p align="center">
  <img src="docs/screenshots/start-menu-search.png" alt="Fuzzy search in the start menu" width="300">
  &nbsp;
  <img src="docs/screenshots/start-menu-folders.png" alt="All Programs with the Utilities folder open" width="300">
</p>

### Explorer

Details, List, Icons, Large icons and Tiles views; a preview pane for pictures
and text; a navigation tree; breadcrumbs; type-ahead; and drag-and-drop.
Copies run **in parallel**, largest files first, with progress and cancel.

![Explorer in Details view with the preview pane](docs/screenshots/explorer-details.png)

### Properties

**⌘I** / **Alt+Enter** shows type, the app that opens the file, size and size
on disk (counted live for folders), dates, picture dimensions and permissions.
You can rename, or set Read-only (and Hidden, on Windows).

<p align="center">
  <img src="docs/screenshots/properties.png" alt="Properties of a folder" width="360">
</p>

### Task Manager

The Windows 7 Task Manager: **Applications** (switch to or close windows),
**Processes** (CPU, memory, disk read/write; end a process or a whole tree;
open its file location) and **Performance** (CPU per core, memory, disk active
and response time, network). Disk figures are real ones read from the OS; the
per-process I/O Wait column appears only on Linux, the one system that records it.

<p align="center">
  <img src="docs/screenshots/taskmgr-processes.png" alt="Task Manager processes" width="400">
  <img src="docs/screenshots/taskmgr-performance.png" alt="Task Manager performance graphs" width="400">
</p>

### Disk Usage

Find out where a disk's space **and its inodes** went. A sortable folder tree
shows each folder's size, item count (files, folders and links), and share of
its parent; a list shows which file types take the most room; and a **treemap**
or **sunburst** draws the whole folder. Switch between **Size** and **Inodes**
to see which folders hold the most data and which hold the most files. The
scan runs in parallel, counts hard links once and doesn't wander onto other
disks. Disk and inode totals for the whole file system sit at the top.

![Disk Usage treemap by size](docs/screenshots/diskusage-treemap.png)

<p align="center">
  <img src="docs/screenshots/diskusage-sunburst.png" alt="Disk Usage sunburst by inode count" width="640">
</p>

### Taskbar

On Windows, a Windows 7–style **taskbar**: the Start orb, pinned programs, a
button for every open window (click to switch, click again to minimize,
right-click to close), the clock and Show desktop. It reserves the bottom of
the screen like the real one, can stand in for the Windows taskbar, opens the
Rustwin start menu from the **Windows key**, and draws the desktop with your
wallpaper and icons.

![The taskbar on Windows](docs/screenshots/taskbar-windows.png)

On macOS it's a **dock** on the side of the screen, next to Apple's: the Start
orb and Explorer, your pinned apps, the other running apps, and your
**minimized windows**. Click an app to switch to it (again to hide it) or a
minimized window to bring it back; right-click an app to pick one of its
windows. Listing windows needs the Accessibility permission.

<p align="center">
  <img src="docs/screenshots/taskbar-dock.png" alt="The taskbar as a dock on macOS, with minimized windows" width="72">
</p>

See the **[user manual](docs/manual.md)** for everything else: installing, all
the shortcuts, settings and troubleshooting. It is also reachable from the Start
menu (**Help and Support**).

## Components

| Crate | Status | What it is |
|---|---|---|
| `crates/shell-core` | ✅ | Shared logic: app discovery, fuzzy search, launching, saved state, the parallel copy engine, file info |
| `crates/shell-ui` | ✅ | Shared drawing: system icons and thumbnails, native menus, the platform look |
| `crates/startmenu` | ✅ | The start menu |
| `crates/explorer` | ✅ | The file manager |
| `crates/taskmgr` | ✅ | The Task Manager |
| `crates/diskusage` | ✅ | Disk space and inode analyser |
| `crates/taskbar` | ✅ | The taskbar and desktop on Windows; a dock with minimized windows on macOS |

## Running from source

```sh
cargo run --release -p startmenu
cargo run --release -p explorer -- ~/Documents
cargo run --release -p taskmgr
cargo run --release -p diskusage -- ~/Downloads
cargo run --release -p taskbar
```

### Developer aids

```sh
RUSTWIN_SCREENSHOT=out.png RUSTWIN_QUERY=term cargo run -p startmenu
scripts/screenshots.sh   # regenerate docs/screenshots/ from a demo home folder
scripts/make-icons.sh    # regenerate assets/icons/ (app icons) from scripts/icons/draw.swift
```

`RUSTWIN_SCREENSHOT` renders the app, saves a PNG of its own window (and nothing
else on the screen), then exits. `scripts/screenshots.sh` does this for every
image in the docs. It uses a made-up home folder, user "Alex", Apple's
built-in apps and `RUSTWIN_DEMO=1` (default accent colour, no extra disks), so
no personal details end up in the images.

## Downloads

Each [GitHub Release](../../releases) has:

- `rustwin-vX.Y.Z-macos.pkg`: installer for macOS 11+ (universal: Apple silicon and Intel).
  It puts **Rustwin Start Menu**, **Rustwin Explorer**, **Rustwin Task Manager**,
  **Rustwin Disk Usage** and **Rustwin Taskbar** in /Applications, clears the quarantine flag so they open normally, and starts the start menu.
- `rustwin-vX.Y.Z-macos.zip`: the same five apps, without the installer.
- `rustwin-vX.Y.Z-windows-x64.msi` and `rustwin-vX.Y.Z-windows-arm64.msi`: installers for
  Windows 10/11 on x64 and Arm64 PCs. They put the five apps in `C:\Program Files\Rustwin`
  and add them to the Start menu; uninstall from **Settings → Apps**.
- `rustwin-vX.Y.Z-windows-x64.zip` and `rustwin-vX.Y.Z-windows-arm64.zip`: `startmenu.exe`,
  `explorer.exe`, `taskmgr.exe`, `diskusage.exe` and `taskbar.exe`, without the installer.

The Windows installers aren't code-signed yet, so SmartScreen may warn the first time:
choose **More info → Run anyway**.

The installer isn't signed with an Apple Developer ID yet, so macOS blocks it the first
time you open it. Allow it once in **System Settings → Privacy & Security → Open Anyway**;
after that nothing else needs approving. (Or download it from Terminal, which skips the
quarantine flag: `curl -LO <pkg url> && open rustwin-*.pkg`.)

If you use the zip instead, clear the flag yourself after unzipping:
`xattr -dr com.apple.quarantine "Rustwin Start Menu.app" "Rustwin Explorer.app" "Rustwin Task Manager.app" "Rustwin Disk Usage.app" "Rustwin Taskbar.app"`.

Maintainers can build the installer locally with
`scripts/macos-pkg.sh VERSION OUT_DIR aarch64-apple-darwin x86_64-apple-darwin`
after `cargo build --release` for those targets.
On Windows, `scripts/windows-msi.sh VERSION OUT_DIR TARGET` (in Git Bash) builds the
`.msi` for `x86_64-pc-windows-msvc` or `aarch64-pc-windows-msvc` with WiX Toolset 5.

## Building for Windows

```sh
cargo check --workspace --target x86_64-pc-windows-gnu   # type-check from macOS
```

Linking from macOS needs a MinGW toolchain (`brew install mingw-w64`). The simplest way to get a binary is to build on Windows with the MSVC toolchain.

## Known gaps / next steps

- The taskbar has no notification area (tray icons) yet. With **Hide the Windows taskbar** on, tray icons aren't shown; turn it off to keep the Windows taskbar's tray.
- The taskbar covers the main screen only.
- Search covers app names only; searching files is planned.

## Contributing: commit messages drive releases

Commit messages follow [Conventional Commits](https://www.conventionalcommits.org/), and the release version is derived from them:

| Commit | Example | Release bump |
|---|---|---|
| `fix:` / `perf:` / `revert:` | `fix(menu): Esc closes All Programs first` | patch: v0.1.**1** |
| `feat:` | `feat(explorer): parallel copy queue` | minor: v0.**2**.0 |
| `feat!:` / `fix!:` or a `BREAKING CHANGE:` footer | `feat!: new settings format` | major: v**1**.0.0 |
| `chore:` `docs:` `ci:` `test:` `style:` `build:` `refactor:` | `docs: screenshots` | no release on its own |

Commits without a prefix count as a patch.

## CI/CD

- **CI** (`.github/workflows/ci.yml`) runs on every push and pull request. It checks formatting and runs the version-script tests, then runs Clippy (with `-D warnings`), the tests and a release build on **macOS and Windows**.
- **Release** (`.github/workflows/release.yml`) runs every time CI passes on `main`:
  1. It works out the next `vX.Y.Z` from the commits since the last tag, using `scripts/next-version.sh`. The proposal and the commit list appear on the run's summary page.
  2. It **waits for the owner's approval** in the protected `release` environment. A newer push replaces an older run that is still waiting, so only the latest `main` can be approved.
  3. After approval, it bumps the version in `Cargo.toml`, commits `chore(release): vX.Y.Z`, tags `main`, builds the macOS and Windows binaries, and publishes the GitHub Release with notes grouped into Breaking / Features / Bug fixes, then announces it on the website.
  - You can also run it by hand (**Actions → Release → Run workflow**) and force a `patch`, `minor` or `major` bump.

Repository setup this needs, done once:
- **Settings → Environments → New environment `release`**, then add yourself under *Required reviewers* and limit *Deployment branches* to `main`.
- No change to *Workflow permissions* is needed. The default stays read-only, and only the tag and publish jobs ask for write access.
- If you protect `main` with required pull requests, allow `github-actions[bot]` to bypass, or the release commit can't be pushed.
- To announce each release on the website (`packaging/wordpress/announce.py`, Software category, comments closed), set the Actions variables `WP_URL` and `WP_USER` and the secret `WP_APP_PASSWORD` (a WordPress application password). It posts through the REST API, so the web server must pass the `Authorization` header to PHP. Without them the release skips the post with a warning, and a website failure only warns.

### Before you push

```sh
scripts/check.sh                   # format, Clippy (-D warnings), tests, version rules, Windows type-check
git config core.hooksPath .githooks  # once per clone: run the check automatically before every push
```

`scripts/check.sh` runs the same steps as CI. If it passes locally, CI will too (the Windows build itself only runs on CI).

## Support rustwin

rustwin is free and open source. If you find it useful, you can support its
development through [GitHub Sponsors](https://github.com/sponsors/Sepiidae).
Bug reports, ideas and pull requests help just as much.

## License

[MIT](LICENSE)
