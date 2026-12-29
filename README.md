# Brisk

A fast, lightweight file explorer for Windows 11. Written in Rust, drawn by itself, without a browser or a UI toolkit inside.

![Two folders side by side, with the folder tree and folder sizes](docs/two-folders.png)

## Download

Get `Brisk.exe` from the [latest release](../../releases/latest) and start it. There is nothing to install: it is one file of 1.5 MB for
64-bit Windows 11. It is not signed, so Windows may warn about it the first time (*More info*, then *Run anyway*).

## What it does

- **Fast**: it reads a folder of 5,000 files in about 4 ms, searches 134,000 names in half a second, and does nothing at all while
  nothing happens.
- **Type to find**: every letter filters the folder. Enter searches all folders below, if nothing is left.
- Tabs, a side bar with places, pins and drives that unfold into a tree of folders, details and pictures, preview with Space.
- **Folders show their size.** On an SSD it is counted by itself, for ten seconds at most; elsewhere, or if it takes longer, point at
  the folder and press *Count*.
- **The cloud and the network are folders like any other.** OneDrive and programs like it stand beside the drives. A file that is
  only in the cloud has a small cloud beside its size, and is never fetched unasked. `\\server` in the address shows what
  that computer shares.
- **Two folders side by side** (Ctrl+3), with Ctrl+F5 to copy and Ctrl+F6 to move to the other side.
- **Many new names at once** (select several, F2): find and replace, or whole new names with numbers. Every name is shown before
  anything happens, and either all are renamed or none.
- Copy, move, rename, new, recycle bin, all by Windows itself, and **undo** for all of it. What was deleted for good, or replaced,
  cannot come back.
- The right-click menu is there at once. *More from Windows* (or Shift with the right button) has what other programs add.

| Many new names at once | Light |
|---|---|
| ![Renaming eleven items at once, with every new name shown first](docs/rename.png) | ![The same window in light colours](docs/light.png) |

## Beside File Explorer

From the command to open a folder until its files are to be seen, on one computer; the middle of five turns each:

| | Brisk | File Explorer |
|---|---|---|
| System32, about 5,250 items | 0.34 s | 0.46 s |
| 22 files | 0.33 s | 0.32 s |

Windows fades every new window in, which takes most of that time in both. File Explorer was running already, Brisk started from nothing.
While nothing happens Brisk uses no processor time; it takes about 65 MB of memory.

## Keys

| | |
|---|---|
| letters | filter; `*` and `?` work too |
| Enter, Backspace, Alt+Up | open, back, folder above |
| Alt+Left, Alt+Right | back, forward |
| Space | preview |
| Ctrl+L, Ctrl+F | address, filter |
| Ctrl+Shift+F | search the folders below for what is in the filter |
| Ctrl+T, Ctrl+W, Ctrl+Tab, Ctrl+N | new tab, close tab, next tab, new window |
| Ctrl+X, Ctrl+C, Ctrl+V, Ctrl+Z | cut, copy, paste, undo |
| Ctrl+Shift+C | copy the path |
| Ctrl+Shift+N, F2, Del, Shift+Del | new folder, rename, recycle bin, delete for good |
| Ctrl+1, Ctrl+2, Ctrl+H | details, pictures, hidden files |
| Ctrl+3, Tab | two folders or one, the other side |
| Ctrl+F5, Ctrl+F6 | copy, move to the other side |

## Opening all folders in Brisk

*Make Brisk the default explorer* in the menu with the three dots does it: double clicks on folders, Windows+E, and other programs that
open a folder. It is off until you choose it, changes only your own user's settings, and the same entry takes it all back.
Windows is told of a copy in `%LOCALAPPDATA%\Brisk`, so the file you started may be moved or thrown away. A newer Brisk
replaces that copy when it is started.

**Turn it off before you delete that folder**, or folders will not open. If that has happened, any copy of Brisk can help:

    brisk --default off

*Show in folder* in other programs, and the windows for opening and saving, still are File Explorer's. That cannot be changed.

## Build

    cargo build --release        needs Rust and the Visual C++ build tools
    cargo test --workspace

    brisk --bench C:\Windows\System32            how long things take on this computer
    brisk --shot C:\Windows picture.png light    paint a picture instead of opening a window
    brisk --default                              which program opens folders; `on` and `off` change it

Settings are in `%LOCALAPPDATA%\Brisk\config.txt`; `BRISK_HOME` puts them elsewhere.

## Inside

| Crate | |
|---|---|
| `core` | what needs no Windows: sorting, filtering, selecting, paths, history, text fields |
| `platform` | what asks Windows: folders, watching, drives, servers, icons, file operations, clipboard, menus |
| `draw` | Direct2D on a transparent picture in the window |
| `app` | tabs, what happens on a click, what it looks like, the window |

Three rules: nothing runs when nothing happens; slow work is done on other threads, which answer with messages; painting writes down
what can be clicked, so the two never disagree.

## Not there yet

- Screen readers see only an empty window.
- Libraries, This PC, the recycle bin and phones cannot be opened as folders; archives open in their own program.
- Searching does not follow links (junctions) to other places. Opening the link and searching there works.
- What other programs change deep inside a folder is seen in its size only after F5 or some minutes. Files with several names (hard
  links, as in `C:\Windows\WinSxS`) count each time, as they do in File Explorer. `≥` means that something could not be read.
- The computers in the network are not listed by themselves; one has to know the name of a server. Folder sizes there are counted only
  when asked for.
- Folders on USB sticks do not notice changes made by other programs until F5, so that a stick can always be taken out.

## Licence

Brisk is free software under the [GNU General Public License, version 3](LICENSE) (GPL-3.0-only). You may use, change and share it; who
passes on a changed version has to pass on its source under the same licence. It comes without any warranty.

Brisk owes its design, its architecture and some of its code to [Smooth](https://github.com/fursonek/smooth) by the Smooth contributors:

- Parts of `core`, `platform` and `app` come from Smooth's crates of that kind, which are GPL-3.0-only: the text field, icons as
  pictures, starting threads, messages to the window, and part of drag and drop. They were changed for Brisk in December 2026.
- `draw` contains code from Smooth's `motion`, `shapes` and `compose`, which are under MIT or Apache-2.0; see its folder.

What else is in the program is listed in [THIRD-PARTY.md](THIRD-PARTY.md). Brisk is not made or endorsed by the authors of Smooth.
