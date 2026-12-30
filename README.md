# rustwin

A fast replacement for the Windows shell, written in Rust. On macOS it runs as a quick launcher for your applications.
Everything is drawn natively on the GPU with [egui](https://github.com/emilk/egui), with no WebView.

## Components

| Crate | Status | What it is |
|---|---|---|
| `crates/shell-core` | ✅ | Shared code: app discovery, fuzzy search, launching, saved state |
| `crates/startmenu` | ✅ first version | A start menu in the style of Windows 7 |
| `explorer` | planned | A file manager in the style of Windows 7: parallel copies, previews, views |
| `desktop` | planned | The desktop and taskbar on Windows; a dock-style launcher on macOS |

## Start menu

```sh
cargo run --release -p startmenu
```

It stays running in the background. There are three ways to open the menu:

| How | Details |
|---|---|
| **Start button** | A round button bottom-left, always on top. It glows on hover. **Drag** it anywhere (the position is saved). **Right-click** to hide it. |
| **Keyboard shortcut** | **Alt+Space** on Windows, **Option+Space** on macOS, from any app. Change it with `hotkey` in the settings file. |
| **Run it again** | Running `startmenu` while it's already running toggles the menu, so any launcher, Dock alias or taskbar pin can open it. |

At the bottom of the menu's right side, **Hide/Show Start button** brings the button back, and **Quit** stops the whole thing.

- **Always current:** launching a newer build replaces the running copy automatically.
- **Opens instantly:** the app list cached last time is shown immediately, and a background thread rescans the disk each time the menu opens.
- **Just type:** search is fuzzy, so `vsc` finds *Visual Studio Code* and `term` puts *Terminal* above *Determinate*.
- **↑/↓** move the selection, **Enter** opens the selected app, and **Esc** clears the search, leaves All Programs, or closes the menu.
- **Right-click** an app to pin or unpin it, or to open its file location. Recently opened apps appear under the pinned ones.
- The menu hides when you click elsewhere.

### Settings

Settings are stored in `startmenu.json` in `~/Library/Application Support/rustwin/` on macOS and in `%APPDATA%\rustwin\` on Windows:

```json
{ "hotkey": "Alt+Space", "show_button": true, "button_pos": [8, 900], "pinned": [], "recent": [] }
```

`hotkey` takes `Ctrl`/`Alt`/`Shift`/`Cmd` (`Win` on Windows) combined with a key, for example `"Ctrl+Shift+Space"`. Set it to `""` to turn the shortcut off. Restart the start menu after changing it.

### Developer aids

```sh
RUSTWIN_SCREENSHOT=out.png RUSTWIN_QUERY=term cargo run -p startmenu
```

This renders the menu, saves a PNG of its own window (and nothing else on the screen), then exits.

## Downloads

Each [GitHub Release](../../releases) has:

- `rustwin-vX.Y.Z-macos.pkg`: installer for macOS 11+ (universal: Apple silicon and Intel).
  It puts **Rustwin Start Menu** and **Rustwin Explorer** in /Applications, clears the
  quarantine flag so both open normally, and starts the start menu.
- `rustwin-vX.Y.Z-macos.zip`: the same two apps, without the installer.
- `rustwin-vX.Y.Z-windows-x64.zip`: `startmenu.exe` and `explorer.exe`.

The installer isn't signed with an Apple Developer ID yet, so macOS blocks it the first
time you open it. Allow it once in **System Settings → Privacy & Security → Open Anyway**;
after that nothing else needs approving. (Or download it from Terminal, which skips the
quarantine flag: `curl -LO <pkg url> && open rustwin-*.pkg`.)

If you use the zip instead, clear the flag yourself after unzipping:
`xattr -dr com.apple.quarantine "Rustwin Start Menu.app" "Rustwin Explorer.app"`.

Maintainers can build the installer locally with
`scripts/macos-pkg.sh VERSION OUT_DIR aarch64-apple-darwin x86_64-apple-darwin`
after `cargo build --release` for those targets.

## Building for Windows

```sh
cargo check --workspace --target x86_64-pc-windows-gnu   # type-check from macOS
```

Linking from macOS needs a MinGW toolchain (`brew install mingw-w64`). The simplest way to get a binary is to build on Windows with the MSVC toolchain.

## Known gaps / next steps

- App icons are coloured letter tiles; real icons (`.icns` / `IShellItemImageFactory`) are not loaded yet.
- Opening the menu with the bare Windows key needs a low-level keyboard hook; it will come with `desktop`. Until then, use the shortcut.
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
  3. After approval, it bumps the version in `Cargo.toml`, commits `chore(release): vX.Y.Z`, tags `main`, builds the macOS and Windows binaries, and publishes the GitHub Release with notes grouped into Breaking / Features / Bug fixes.
  - You can also run it by hand (**Actions → Release → Run workflow**) and force a `patch`, `minor` or `major` bump.

Repository setup this needs, done once:
- **Settings → Environments → New environment `release`**, then add yourself under *Required reviewers* and limit *Deployment branches* to `main`.
- No change to *Workflow permissions* is needed. The default stays read-only, and only the tag and publish jobs ask for write access.
- If you protect `main` with required pull requests, allow `github-actions[bot]` to bypass, or the release commit can't be pushed.

### Before you push

```sh
scripts/check.sh                   # format, Clippy (-D warnings), tests, version rules, Windows type-check
git config core.hooksPath .githooks  # once per clone: run the check automatically before every push
```

`scripts/check.sh` runs the same steps as CI. If it passes locally, CI will too (the Windows build itself only runs on CI).

## License

[MIT](LICENSE)
