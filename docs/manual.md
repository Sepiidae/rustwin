# rustwin user manual

rustwin is a set of shell apps written in Rust: a **start menu** and
**taskbar**, a file manager (**Explorer**), a **Task Manager** and a **Disk
Usage** analyser, all in the style of Windows 7. On Windows they're meant to
replace the built-in shell. On macOS they run alongside Finder and the Dock as a
quick launcher, a second dock and a second file manager.

The screenshots are from macOS. On Windows the apps look the same, apart from
the system font and accent colour.

- [Installing](#installing)
- [Start menu](#start-menu)
- [Taskbar](#taskbar)
- [Explorer](#explorer)
- [Properties](#properties)
- [Task Manager](#task-manager)
- [Disk Usage](#disk-usage)
- [Keyboard shortcuts](#keyboard-shortcuts)
- [Settings files](#settings-files)
- [Troubleshooting](#troubleshooting)

---

## Installing

Download the newest release from the
[Releases page](https://github.com/Sepiidae/rustwin/releases).

### macOS (11 Big Sur or later, Apple silicon or Intel)

1. Download `rustwin-vX.Y.Z-macos.pkg` and open it.
2. The first time, macOS says it can't check the package for malicious
   software, because it isn't signed with an Apple Developer ID yet. Open
   **System Settings → Privacy & Security**, scroll down and click
   **Open Anyway**, then open the package again.
3. Click through the installer. It puts **Rustwin Start Menu**, **Rustwin
   Explorer**, **Rustwin Task Manager**, **Rustwin Disk Usage** and
   **Rustwin Taskbar** in
   /Applications, clears the quarantine flag so they open without
   further prompts, and starts the start menu.

To start the start menu automatically, add **Rustwin Start Menu** under
**System Settings → General → Login Items**.

### Windows 10/11 (x64 or Arm64)

1. Download the installer for your PC: `rustwin-vX.Y.Z-windows-x64.msi` for
   most PCs, or `rustwin-vX.Y.Z-windows-arm64.msi` for Arm PCs (Snapdragon).
   **Settings → System → About → System type** says which you have.
2. Open it. Because it isn't code-signed yet, Windows SmartScreen may warn
   "Windows protected your PC": choose **More info → Run anyway**.
3. Follow the steps. The apps go in `C:\Program Files\Rustwin` and appear in the
   Start menu as **Rustwin Start Menu**, **Rustwin Explorer**, **Rustwin Task
   Manager**, **Rustwin Disk Usage** and **Rustwin Taskbar**. Installing a
   newer version replaces the old one; uninstall from **Settings → Apps**.
4. Open **Rustwin Taskbar**, right-click it and tick **Start with Windows**.
   The taskbar starts the start menu when you first click Start.

If you'd rather not install, the `.zip` for your PC holds the same five `.exe`
files: unzip them anywhere, keep them together, and run `taskbar.exe`.

---

## Start menu

![The start menu with pinned and recent apps](screenshots/start-menu.png)

### Opening it

| How | Details |
|---|---|
| **Dock icon** (macOS) | While it runs, **Rustwin Start Menu** stays in the Dock. Click the icon to open or close the menu. Opening the app from the Dock, Launchpad or Spotlight also opens the menu. |
| **Start button** | The round button in the bottom-left corner of the screen. It stays on top of other windows and glows when you point at it. |
| **Keyboard shortcut** | **Alt+Space** on Windows, **Option+Space** on macOS, from any app. |
| **Taskbar** | The Start button on the [taskbar](#taskbar), or the **Windows key** while the taskbar runs. The floating Start button hides itself while the taskbar runs. |
| **Run it again** | Opening the app while it's already running opens or closes the menu, so a Dock icon, taskbar pin or launcher works too. |

![The Start button](screenshots/start-button.png)

Until you click **Got it**, the menu shows a tip at the top listing these ways
to open it.

**Drag** the Start button to move it; the position is remembered. If it's in
your way, **right-click** it, or choose **Hide Start button** in the menu, to
hide it. The shortcut keeps working, and **Show Start button** in the menu
brings the button back.

### Finding and starting apps

- The left side lists your **pinned** apps, then the ones you opened
  **recently**.
- **All Programs** lists every installed app, A to Z, followed by **folders**.
  Click a folder (or press **Enter** or **→**) to open it in place, and again
  (or **←**) to close it. See [Organizing with folders](#organizing-with-folders).
- **Just type** to search. Matching is fuzzy, so `vsc` finds *Visual Studio
  Code* and `cal` finds *Calendar* and *Calculator*.
- **↑/↓** move the highlight, **Enter** opens the highlighted app, and **Esc**
  clears the search, leaves All Programs or closes the menu.
- **Right-click** an app to pin or unpin it, or to open its file location.
- The menu closes when you click anywhere else.

![Searching for "cal"](screenshots/start-menu-search.png)

### Help and Support

**Help and Support** is the last entry in the right-hand column. It opens this
manual for the version you are running
(`https://github.com/Sepiidae/rustwin/blob/v<version>/docs/manual.md`) in your
default browser. Searching for `help`, `manual` or `support` also finds it, and
the taskbar's right-click menu has it too (**User manual**).

If the browser can't be started, it opens the copy that ships with the install:

| OS | Offline copy |
|---|---|
| Windows | `manual.md` in the install folder, next to `README.md` (the zip also has the screenshots) |
| macOS | `Contents/Resources/manual.md` inside **Rustwin Start Menu.app** (the zip also has it, with the screenshots) |

If neither works, the menu shows an error at the bottom of the left column.

### Organizing with folders

All Programs mirrors the folders your apps are installed in, so you organize the
menu by organizing those folders:

| OS | Folders that appear in All Programs |
|---|---|
| macOS | Subfolders of `/Applications`, `~/Applications` and `/System/Applications`, for example **Utilities** |
| Windows | Subfolders of the Start Menu's `Programs` folders, for example **Accessories** or a folder an installer created |

Folders with the same name merge, so Apple's Utilities and your own
`/Applications/Utilities` appear as one **Utilities** folder. To group apps,
make a folder and move apps or shortcuts into it. On macOS, use Finder:
**File → New Folder** inside Applications. On Windows, open
`%APPDATA%\Microsoft\Windows\Start Menu\Programs`. The menu picks up the
change the next time it opens.

**Search ignores folders**: typing finds an app wherever it lives.

![All Programs with the Utilities folder open](screenshots/start-menu-folders.png)

The right side opens your Documents, Pictures, Music, Downloads and home
folders, Applications (macOS) and System Settings / Control Panel. **Quit**
closes the start menu.

**Shut down…** asks first, since shutting down closes every app. Click **Shut
down** to confirm, or **Cancel**, **Esc** or a click outside the menu to keep
working. Enter never confirms, so a stray key press can't turn the computer off.

<img src="screenshots/start-menu-shutdown.png" alt="The shutdown confirmation" width="300">

---

## Taskbar

The taskbar is a Windows 7–style bar on Windows and a side dock on macOS. It
works with the start menu: its Start button opens the menu just above (or
beside) it, and while it runs the start menu's floating button hides itself.

### On Windows

![The taskbar on Windows](screenshots/taskbar-windows.png)

From left to right:

- **Start** opens the start menu. So does tapping the **Windows key** on its
  own; Windows-key shortcuts such as **Win+E** and **Win+R** still work.
- **Pinned programs** start with a click. Right-click one to unpin it or open
  its file location. Pin more by dropping a program or shortcut on the
  taskbar, or with **Pin this program to taskbar** on a window's button or
  **Pin to taskbar** on a desktop icon.
- **A button for each open window.** Click to switch to it; click the active
  window's button to minimize it. Minimized windows have grey titles.
  Right-click for **Restore** / **Minimize**, **Close window** and **Pin this
  program to taskbar**.
- **The clock**, with the full date when you point at it.
- **Show desktop**, the sliver at the far right: minimizes everything, and a
  second click brings it back.

The taskbar reserves the bottom of the screen, so maximized windows stop above
it. Behind all windows it draws the **desktop**: your Windows wallpaper, and
icons for Computer, the Recycle Bin and everything in your Desktop folder.
Double-click to open, drag to select, press Delete to recycle, and right-click
for more (including **Set as desktop background** on a picture).

Right-click an empty part of the taskbar for its options:

| Option | What it does |
|---|---|
| **Task Manager** | Opens Rustwin Task Manager (or Windows' own) |
| **Show the desktop** | Minimize every window, or bring them back |
| **User manual** | Opens this manual |
| **Rustwin desktop** | Draw the desktop and its icons (on by default) |
| **Desktop icons** | Show the icons on it |
| **Hide the Windows taskbar** | Hide Windows' own taskbar while this one runs (on by default). It comes back when you exit, and after a crash |
| **Windows key opens this Start menu** | Tap the Windows key for the Rustwin menu (on by default) |
| **Start with Windows** | Start the taskbar when you sign in |
| **Exit taskbar** | Close it and bring back the Windows taskbar |

There's no notification area (tray icons) yet. If you need them, turn off
**Hide the Windows taskbar**; the two taskbars then sit one above the other.

### On macOS

<img src="screenshots/taskbar-dock.png" alt="The dock with minimized windows" width="72" align="right">

The taskbar is a dock on the left edge of the screen (right-click it to move
it to the right). From the top:

- **Start** opens the start menu beside the dock; **Explorer** opens a window.
- **Pinned apps**, then a line and the **other running apps**. A dot marks
  the ones that are running. Click an app to switch to it; click the app
  that's in front to hide it.
- **Minimized windows**, each on a small card with its app's icon. Click one
  to bring it back.
- The **Trash**.

Point at an icon to see its name. Right-click an app to pick one of its
windows (minimized ones say so), show or hide it, keep it in or remove it
from the dock, show it in Finder, or quit it. Drop apps from Finder onto the
dock to pin them. Right-click the Start button or an empty spot for the
dock's own options: which edge it's on, icon size, **Open at Login**, **User
Manual** (this manual) and Quit.

**Windows need your permission.** To list apps' windows and minimized
windows, macOS requires the Accessibility permission. Until you allow it, the
dock shows a yellow ⊞ button: click it, then turn on **Rustwin Taskbar** in
**System Settings → Privacy & Security → Accessibility**. Everything else
works without it.

---

## Explorer

![Explorer in Details view, previewing a text file](screenshots/explorer-details.png)

Open **Rustwin Explorer** (macOS) or run `explorer.exe` from the rustwin folder
(Windows). You can also pass a folder: `explorer ~/Projects`.

### Getting around

- **Navigation pane** (left): favourites, libraries (Documents, Pictures,
  Music, Videos) and your disks. Click the **▷** arrow to expand a folder
  without leaving the current one, or double-click its name.
- **Address bar** (top): shows where you are, for example **Home ▸
  Documents**. Click any part to jump there. Click the empty space after the
  path, or press **⌘L / Ctrl+L**, to type a path. `~` means your home folder.
- **Back, Forward and Up** buttons, plus the keyboard shortcuts listed below.
- **Search box** (top right): filters the current folder as you type.
- **Type-ahead:** with the file list focused, type the start of a name to jump
  to it.

### Views

Choose a view from the view button in the toolbar (**Details ▾** in the
screenshot), from **View** in the right-click menu, or with ⌘1–⌘5 from the
macOS **View** menu:

| View | Good for |
|---|---|
| **Large icons** | Pictures: shows big thumbnails |
| **Medium icons** | A compact grid with thumbnails |
| **List** | Many files at once |
| **Details** | Name, date modified, type and size in columns; click a header to sort and click again to reverse |
| **Tiles** | Medium icons with file details beside them |

![Large icons view with picture thumbnails and the preview pane](screenshots/explorer-pictures.png)

### Preview pane

The pane on the right shows the selected file: pictures, the start of text
files, and size, date and location for everything. Turn it on and off with
**Hide preview / Show preview** in the toolbar.

### Selecting

Click to select. **⌘-click / Ctrl-click** adds or removes single items,
**Shift-click** selects a range, and **⌘A / Ctrl+A** selects everything. Arrow
keys, **Home** and **End** move the selection.

### Copying and moving

- **Cut, Copy and Paste** work as usual: shortcuts, right-click menu,
  **Organize**, or the macOS **Edit** menu.
- **Drag** items onto a folder in the list, the navigation pane or the address
  bar to **move** them. Hold **Option** (macOS) or **Ctrl** (Windows) while
  dropping to **copy** instead.
- **Drop files from other apps** (Finder, the desktop) to copy them into the
  current folder.
- Copies run **in parallel** on several threads, largest files first, so big
  folders copy noticeably faster. Moves on the same disk are instant. A
  progress window shows speed and time left, and you can cancel.
- If a name is already taken, the new copy is named `name (2)`, so nothing is
  overwritten.

### Other file operations

| To | Do |
|---|---|
| Open | Double-click, **Enter**, or **⌘↓** on macOS |
| Rename | **F2** or right-click → **Rename**, then type and press **Enter** (**Esc** cancels) |
| Make a folder | **New folder** in the toolbar, or **⌘⇧N / Ctrl+Shift+N** |
| Delete | **⌘⌫** on macOS (moves to the Trash) or **Delete** on Windows (moves to the Recycle Bin) |
| Copy the full path | Right-click → **Copy path**, or **⌥⌘C / Ctrl+Alt+C** |
| Show hidden files | **Organize → Show hidden files**, or **⌘⇧.** on macOS |
| Open a new window | Right-click a folder → **Open in new window**, or **⌘N / Ctrl+N** |

### macOS menu bar and menus

On macOS, Explorer uses the standard menu bar, with **File**, **Edit**,
**View** and **Go** menus like Finder's, and its right-click menus are native
macOS menus. Every command in them is also available from the toolbar and the
keyboard.

---

## Properties

![Properties of the Documents folder](screenshots/properties.png)

Select one or more items and press **⌘I** (macOS) or **Alt+Enter** (Windows),
or right-click → **Properties**. Right-click empty space for the current
folder's properties.

The window shows the type, the app that opens the file, location, size, size on
disk (the space it really takes, in whole disk blocks), and the created,
modified and accessed dates. Pictures also show their dimensions, and links
show their target. For folders, **Size** and **Contains** count up live while
Explorer adds up everything inside.

You can rename the item from the name box, and change **Read-only** (and
**Hidden**, on Windows). **Apply** saves the changes and keeps the window open,
and **OK** saves and closes it.

---

## Task Manager

Open **Rustwin Task Manager** from /Applications (macOS) or run `taskmgr.exe`
(Windows). It has three tabs.

**Applications** lists the apps with windows. **Switch To** (or double-click,
or Enter) brings one to the front; **End Task** (or Delete) asks it to quit,
the same as quitting it normally. Right-click → **Go To Process** shows it on
the Processes tab.

![Task Manager processes](screenshots/taskmgr-processes.png)

**Processes** lists your processes with CPU, memory and how fast each is
reading from and writing to disk. Tick **Show processes from all users** to
include system ones. Click a column header to sort, type in the search box to
filter. **End Process** (or Delete) stops the selected process after you
confirm; right-click for **End Process Tree** (it and everything it started)
and **Open File Location**. On Linux there's also an **I/O Wait** column: the
share of time the process spent waiting for the disk. macOS and Windows don't
record that per process, so the column only appears where the numbers are real.

![Task Manager performance](screenshots/taskmgr-performance.png)

**Performance** graphs CPU (one per core, or all together from **View → CPU
History**), memory, network, and the disk's **active time** (how busy it is)
and **response time** (how long a read or write takes on average). The Disk
box also shows queue length on Windows and Linux, and CPU I/O wait on Linux,
where it's drawn in yellow on the combined CPU graph.

**View → Update Speed** sets how often the figures refresh (High 0.5 s,
Normal 1 s, Low 4 s, or Paused); **⌘R** / **Ctrl+R** refreshes once.
**Options → Always On Top** keeps the window above others.

---

## Disk Usage

Open **Rustwin Disk Usage** from /Applications (macOS) or run `diskusage.exe`
(Windows). It scans your home folder straight away; to scan something else,
type a folder in the box at the top and press Enter, pick one from **Disks**,
or start it with a folder: `diskusage D:\Projects`.

![Disk Usage treemap](screenshots/diskusage-treemap.png)

**Size or inodes.** **Size** measures the space files take on disk. **Inodes**
counts items instead: every file, folder and link uses one inode, so this
finds the folders full of tiny files (caches, `node_modules`, mail) that can
exhaust a disk's inodes long before its space. The strip under the toolbar
shows the whole disk: space used and free, and inodes used out of the disk's
total. (NTFS on Windows has no fixed number of inodes, so there's no inode
total there.)

**The folder tree** lists every folder with its size, number of items, files
and subfolders, the newest change inside, and its share of the folder above
(by size or by inodes). Click a column to sort. Click ⏵ or double-click a
folder to open it; ← and → do the same from the keyboard.

**File types** lists the extensions taking the most room. The biggest have
their own colour in the treemap; click one to highlight just those files.

**Treemap** (⌘1 / Ctrl+1): every file is a rectangle, sized by its share.
**Sunburst** (⌘2 / Ctrl+2): the folder is the disc in the middle, and each
ring outward is one level deeper. Hover over anything to see its path and
size in the status bar; click to select it in the tree. Double-click to zoom
into a folder, and press Backspace, ⌘↑ / Ctrl+↑, **⬆ Zoom Out** or the middle
of the sunburst to go back out.

![Disk Usage sunburst by inodes](screenshots/diskusage-sunburst.png)

Right-click an item to open it, show it in Finder (or Explorer), copy its path
or **Move to Trash** (Recycle Bin on Windows) after you confirm. The totals
update straight away.

How it counts: sizes are space on disk (what `du` reports), hard-linked files
count once, symlinks are counted but not followed, and other disks mounted
inside the folder are skipped. Copies that share space on disk (APFS clones on
macOS) each count in full, as with `du`, so a folder's total can come to more
than the disk has used; an ⓘ next to the total points this out. On macOS, folders protected by privacy settings
are listed as "(no access)"; to include them, give Rustwin Disk Usage **Full
Disk Access** in **System Settings → Privacy & Security**.

---

## Keyboard shortcuts

On Windows, use **Ctrl** where macOS uses **⌘**.

### Start menu

| Key | Action |
|---|---|
| Option+Space (macOS) / Alt+Space (Windows) | Open or close the menu |
| Type | Search |
| ↑ ↓, Enter | Move, open |
| Esc | Clear search → leave All Programs → close |

### Explorer

| macOS | Windows | Action |
|---|---|---|
| ⌘[ / ⌘] | Alt+← / Alt+→ | Back / Forward |
| ⌘↑ | Alt+↑ | Enclosing folder |
| ⌘↓ | Enter | Open selection |
| ⌘L | Ctrl+L | Type a path |
| ⌘N | Ctrl+N | New window |
| ⌘⇧N | Ctrl+Shift+N | New folder |
| ⌘I | Alt+Enter | Properties |
| F2 | F2 | Rename |
| ⌘⌫ | Delete | Move to Trash / Recycle Bin |
| ⌘C ⌘X ⌘V | Ctrl+C X V | Copy, cut, paste |
| ⌥⌘C | Ctrl+Alt+C | Copy path |
| ⌘A | Ctrl+A | Select all |
| ⌘R | F5 / Ctrl+R | Refresh |
| ⌘1 … ⌘5 | | Large icons, Medium icons, List, Details, Tiles |
| ⌘⇧. | | Show hidden files |
| ⌘W | | Close window |
| Esc | Esc | Clear the selection |

### Task Manager

| macOS | Windows | Action |
|---|---|---|
| ⌘1 ⌘2 ⌘3 | Ctrl+1 2 3 | Applications, Processes, Performance |
| ⌘R | Ctrl+R | Refresh now |
| ↑ ↓ | ↑ ↓ | Move the selection |
| Enter | Enter | Switch to the selected app |
| Delete / ⌫ | Delete | End the selected task or process |
| ⌘W | Ctrl+W | Close window |

### Disk Usage

| macOS | Windows | Action |
|---|---|---|
| ⌘O | Ctrl+O | Type a folder to scan |
| ⌘R | Ctrl+R | Scan again |
| ⌘1 / ⌘2 | Ctrl+1 / Ctrl+2 | Treemap / Sunburst |
| ↑ ↓ ← → | ↑ ↓ ← → | Move through the tree, fold and unfold |
| Enter | Enter | Zoom into the selected folder |
| Backspace / ⌘↑ | Backspace / Ctrl+↑ | Zoom out |
| ⌥⌘C | Ctrl+Alt+C | Copy path |
| ⌘⌫ | Delete | Move to Trash / Recycle Bin |
| Esc | Esc | Clear the selection |

---

## Settings files

Settings are saved automatically in plain JSON. You only need to edit them for
the options below.

| OS | Folder |
|---|---|
| macOS | `~/Library/Application Support/rustwin/` |
| Windows | `%APPDATA%\rustwin\` |

**`startmenu.json`**

```json
{ "hotkey": "Alt+Space", "show_button": true, "button_pos": [8, 900], "pinned": [], "recent": [] }
```

- `hotkey`: any of `Ctrl`, `Alt`, `Shift`, `Cmd` (`Win` on Windows) plus a key,
  for example `"Ctrl+Shift+Space"`. Use `""` to turn the shortcut off. Restart
  the start menu after changing it.
- `show_button`: `false` hides the Start button.

**`taskbar.json`**: pinned apps (`pinned`), the dock's edge (`dock_edge`,
`"Left"` or `"Right"`) and icon size (`dock_icon_size`), a desktop picture
(`wallpaper`, a path; `null` uses the system's), and the options from the
taskbar's right-click menu. `system_taskbar_state` remembers how the Windows
taskbar was set up before Rustwin hid it; don't edit it.

**`explorer.json`**: the view, sort order, and whether hidden files and the
preview pane are shown. All of these can be changed from Explorer itself.

---

## Troubleshooting

**macOS says the app "can't be opened" or is "damaged".** That's the
quarantine flag on a download that isn't signed. Use the `.pkg` installer, or
for the zip run
`xattr -dr com.apple.quarantine "Rustwin Start Menu.app" "Rustwin Explorer.app"`.

**The shortcut doesn't open the menu.** Another app may already use it. On
macOS, Option+Space can clash with input-source switching or launchers. Pick
another combination in `startmenu.json`.

**Nothing happens when I open the start menu app.** It's probably already
running with its button hidden. Press the shortcut, or open the app again to
open the menu, then choose **Show Start button**.

**The Windows taskbar is gone.** Exit the Rustwin taskbar (right-click it →
**Exit taskbar**) and the Windows taskbar comes back. If Rustwin was closed
some other way, start it again and untick **Hide the Windows taskbar**, or
restart Windows Explorer from Task Manager.

**The dock doesn't show windows.** Allow **Rustwin Taskbar** under **System
Settings → Privacy & Security → Accessibility**. After installing a new
version you may need to turn it off and on again there.

**Running two copies.** The start menu and the taskbar each allow one copy
per user. Opening it
again opens the menu in the copy that's already running, and a newer build
replaces an older one automatically.
