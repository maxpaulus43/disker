# Disker

A disk-space visualizer for Windows in the spirit of DaisyDisk: scan a drive or folder, see what takes the space on a sunburst map, stage files and folders for deletion, then delete the staged set in one batch.

Written in Rust on the [Rune](https://github.com/anomalyco/rune) UI framework. The concept and layout follow DaisyDisk; the palette, artwork and styling are our own.

## Hard rules

- **No comments in the code.** No `//`, `/* */`, or doc comments. Names and structure must carry the meaning.
- **No unit tests.** No `#[test]`, no `tests/` folder, no `cargo test` as verification.
- **Verify by rendering.** Every change is checked by rendering the app headlessly to PNG and looking at the result (see Verification). Work is not done until the screenshots show it functioning and looking right.
- Commit on `master` after each milestone has been verified with screenshots.

## Toolchain

- Rust stable, `x86_64-pc-windows-msvc` (rustup, installed via winget), with VS 2022 C++ Build Tools.
- `cargo` lives in `%USERPROFILE%\.cargo\bin`; add it to `PATH` in shells that predate the install.
- Rune is pre-release. Pin one rev of its `dev` branch for the `rune` dependency and for every entry in the workspace `[patch.crates-io]` block (copy the current list from Rune's root `Cargo.toml` at that rev). Starting rev: `31ee2a129bfd5110c0d70294b9dc602f3b506458`.
- Start from Rune's `examples/hello`, `examples/shapes` (canvas, `Shape`, `Path`), `examples/drop-files`, `examples/matched`, and `crates/rune/README.md`. Use `rune-kit` for standard controls.

## Product decisions

### Screens

1. **Start**: list of drives, each with name, capacity, a used/free bar and a Scan button; plus "Scan folder…" (picker) and dropping a folder onto the window.
2. **Scanning**: progress for the running scan (items counted, bytes found, current path), cancellable.
3. **Map**: sunburst on the left, sidebar list on the right, breadcrumb path on top, collector tray at the bottom.

Nothing is persisted between launches. Every launch starts at the drive list and every scan is fresh.

### Sunburst map

- Centre is the current folder; each ring outward is one level deeper. Petal angle is proportional to size; siblings are sorted by size.
- Folders are coloured: one hue per top-level child, shading with depth. Files are grey.
- Items too thin to draw are merged into one translucent "smaller objects" petal, which expands into a full list in the sidebar.
- Hovering a petal highlights it and shows its contents and size in the sidebar. Clicking a folder petal drills in; clicking the centre goes up one level. The breadcrumb jumps to any ancestor.
- The drive's free space and a "hidden space" item (used space the scan could not attribute: restricted folders, system-reserved areas) are shown for whole-drive scans.

### Sizes

- Sizes are **size on disk** (allocated bytes): what deleting the item would free. Compressed, sparse and cloud-placeholder files count for what they occupy.
- Hard-linked files are counted once. Junctions and symlinks are not followed.

### Scanning

- **Whole NTFS drives**: read the Master File Table directly (needs administrator). The app starts unelevated and **elevates on demand**: choosing the fast scan relaunches elevated through a UAC prompt; declining falls back to the directory walk.
- **Folders, non-NTFS drives, and the fallback**: a multi-threaded directory walk with normal Windows file APIs. Unreadable folders appear as restricted.
- Both engines produce the same tree model. Scanning runs off the UI thread; no file I/O in the frame loop.
- Rescan the current folder or the whole root without restarting.

### Staging and deleting

- Staging never touches the disk. Ways to stage or unstage an item:
  - drag a petal or sidebar row onto the collector
  - right-click menu ("Stage for deletion")
  - `Delete` key on the hovered or selected item
  - a button on each sidebar row, shown on hover
- The collector shows the staged count and total size, and expands to a list where items can be removed individually. Staged items are marked on the map and in the sidebar.
- Staging an item that contains or is contained by an already staged item keeps only the outermost one.
- Drive roots, the Windows directory, Program Files, and the user profile root cannot be staged (our safety default, not a user decision yet).
- **Delete** starts a 5-second countdown with Cancel; no modal dialog. This applies to both modes.
- Deleted items go to the **Recycle Bin by default**; a toggle switches to permanent deletion.
- After a delete the map updates in place: removed items disappear and ancestor sizes shrink. Failures (locked, access denied) are reported per item and those items stay in the tree.

### Other actions

- Show in Explorer and Open, from the context menu.

### Appearance and motion

- Light and dark variants that **follow the Windows theme**.
- Animated: drill-in and drill-out of the sunburst, hover highlight, petals arriving during and after a scan, items flying into the collector, the delete countdown, and the map closing up after a delete. Use Rune springs and matched transitions; reference DaisyDisk's product videos for feel.

## Verification

Debug builds include Rune's headless CLI, which uses the real renderer on a virtual clock:

```sh
target/debug/disker --list-scenes
target/debug/disker --snap out.png --scene <name> [--theme dark] [--at 0.4] [--settle] [--size 1200x800]
target/debug/disker --tree tree.json --settle
target/debug/disker --script scripts/<flow>.json --frames 24 --every 3 --strip strip.png
```

- Register scenes (`AppSpec::scenes`) for every screen and state: start, scanning, map at root, map drilled in, hover, smaller-objects expanded, collector with items, countdown, post-delete, restricted/hidden space, each in light and dark.
- Scenes are backed by a built-in synthetic tree so screenshots are deterministic and need no disk access.
- Animations are checked with `--strip` frame strips driven by `--script` input (hover, click, drag to collector, delete).
- Real behaviour is checked end to end against a throwaway directory tree created in a temp folder: scan it, compare totals with the known sizes, stage items, delete, and confirm on disk that exactly the staged items are gone. Never run delete verification against real user data.
- The MFT path is checked by scanning a real drive elevated and comparing totals with the directory walk and with the drive's reported used space.
- Write screenshots under `target/`, never into the source tree.

### How the checks are run in practice

- `DISKER_SYNC=1` makes scans and deletes run inline, so a headless run on the virtual clock sees their results. A folder path as a positional argument scans it at launch: `DISKER_SYNC=1 target/debug/disker <folder> --script scripts/delete-flow.json --snap out.png --at 8`.
- Sidebar rows are keyed `row/<id>` with `row/<id>/stage` for the stage button; ids are stable for an unchanged folder. Get them from `--tree` before writing a script. Each run of a delete script really deletes, so run it once per sandbox state.
- `disker --scan-report <path> [--mft] [--report-out file]` prints engine, time, totals and the largest children without opening a window.
- Scenes: `start`, `scanning`, `map`, `reveal`, `drilled`, `zoom`, `zoom-out`, `hover`, `smaller`, `staged`, `collector`, `flight`, `countdown`, `deleted`, `menu`, `protected`, `icon`, `update`.
- Rune `Color` is linear-light; hex values must be sRGB-decoded (see `look.rs`).
- A `poll` that steps its own animation must call `tx.wake_after(Duration::ZERO)` while it is animating; returning `true` does not schedule the next frame in a real window. Headless runs render every frame regardless, so they cannot show this.
- Smoothness is measured in a real window on the wall clock, not headlessly: `target/debug/disker --scene map --window-script scripts/drill-hold.json --native --trace target/native.jsonl`, then `node scripts/frame-times.js target/native.jsonl`. It prints each run of consecutive frames with its fps and frame-gap p50/p95/max. An animation must show as one unbroken run for its full duration, with max gap under about two frames at the paced rate.

## Release

- Personal project, MIT licensed, unsigned (no paid certificate), published from `maxpaulus43/disker` on GitHub. No installer: the release is a zip of `disker.exe`, `disker.pdb`, `LICENSE` and `THIRD_PARTY_NOTICES.md`.
- To release: bump `version` in `Cargo.toml`, commit, tag `v<version>` and push the tag. `.github/workflows/build.yml` builds on every push and publishes a GitHub release for a tag; it fails if the tag and the version differ.
- **Icon**: drawn by `ui/logo.rs`, the same code as the logo on the start screen. After changing it, render the `icon` scene at 16, 20, 24, 32, 40, 48, 64, 128 and 256 px (`--scene icon --theme dark --size NxN --scale 1`) into `target/icon/`, then `node scripts/make-icon.js target/icon assets/disker.ico`. Copy the 256 px render to `assets/linux/io.github.maxpaulus43.disker.png` for Linux. `build.rs` embeds it as resource 1 with the version info and manifest.
- **Single instance**: `rune::single_instance` in `main`; a second launch brings the first window forward. Runs with tooling flags or `DISKER_SYNC` skip it. The fast-scan relaunch releases the name first and takes it back if UAC is declined.
- **Crash log**: a panic on any thread appends the version, message, location and backtrace to `%LOCALAPPDATA%Diskercrash.log`, shows where it is, and exits. `DISKER_SYNC=1 disker --crash-test` exercises it without the message box.
- **Update check**: one request per launch to the GitHub releases API through the system `curl.exe`; a newer tag shows a banner on the start screen with a Download button that opens the release page. Nothing is downloaded or installed. `disker --update-check [owner/repo]` prints the result.

## Linux

- `src/platform/linux.rs`. Drives are the outermost readable mount of each `/dev/*` block device in `/proc/self/mountinfo` (btrfs subvolume mounts collapse into one drive). The walk does not cross into other mounts. Sizes are `st_blocks × 512`; hard links count once; reflinked or snapshot-shared btrfs extents count once per file.
- No fast scan, no elevation. Trash is the freedesktop Trash (`trash` crate). Protected: `/`, top-level system dirs, `/home`, `$HOME`, mount points.
- Theme, Show in File Manager (`FileManager1.ShowItems`, else `xdg-open`), single instance (D-Bus) come from Rune. `configure_app_icon` sets the app id `io.github.maxpaulus43.disker`, matching the desktop entry.
- Crash log: `$XDG_STATE_HOME/disker/crash.log` (default `~/.local/state`); dialog via `zenity` or `kdialog` when present.
- Release: `scripts/package-linux.sh` builds `disker-<v>-linux-x64.tar.gz` (stripped `bin/disker`, desktop entry, 256 px icon, licenses) plus an AUR `disker-bin` `PKGBUILD` and `.SRCINFO` from `packaging/aur/PKGBUILD.in`. CI attaches all three to the release; push the PKGBUILD and .SRCINFO to the AUR repo by hand.
- Headless runs from an agent shell need no display. A real window needs `WAYLAND_DISPLAY`, `XDG_RUNTIME_DIR` and `DBUS_SESSION_BUS_ADDRESS` from the session.

## Status

- Verified by screenshot and on disk: start, scanning, map, drill in/out, hover, smaller objects, all four staging routes, collector panel, countdown, Recycle Bin delete, permanent delete, per-item failure report, in-place map update, both themes, the async scan path (`--realtime`), and a real 1.3M-file scan.
- Checked by hand by the owner in a real window: the MFT scanner, the UAC relaunch, Show in Explorer, Open, the folder picker and dropping a folder. `scan::run` still discards an MFT result whose total is implausible against the volume's used space and falls back to the walk.
- After a folder delete fails partway, that folder is rescanned automatically; the notice counts only fully deleted items as freed.

## Milestones

1. Project skeleton on pinned Rune; window with theme following the system; headless snap working.
2. Tree model and directory-walk scanner; start and scanning screens.
3. Sunburst map with sidebar, breadcrumb, hover, drill in and out, smaller objects.
4. Staging through all four routes; collector tray.
5. Batch delete with countdown, Recycle Bin and permanent modes, in-place map update.
6. Show in Explorer, Open, rescan, free and hidden space.
7. NTFS MFT scanner with on-demand elevation.
8. Motion pass and visual polish in both themes.
