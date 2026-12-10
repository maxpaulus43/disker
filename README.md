# Disker

See what fills your disks on a sunburst map, stage what you want gone, then delete it in one batch. For Windows, macOS and Linux.

![Disker map of a drive](docs/screenshots/map.png)

## Download

Get the latest build from [Releases](https://github.com/maxpaulus43/disker/releases/latest).

| System | File | Install |
|---|---|---|
| Windows 10/11 (x64) | `disker-<version>-windows-x64.zip` | Unzip and run `disker.exe`. |
| macOS 13+ (Apple silicon) | `disker-<version>-macos-arm64.zip` | Unzip and move `Disker.app` to Applications. |
| Linux (x64, glibc 2.35+) | `disker-<version>-linux-x64.tar.gz` | Extract into `~/.local` or `/usr/local`: `tar -xzf disker-*.tar.gz -C ~/.local` |
| Arch Linux | `disker-bin.PKGBUILD` | Save as `PKGBUILD` in an empty folder, then `makepkg -si`. |

Builds are not code-signed. Windows SmartScreen and macOS Gatekeeper warn on first launch: choose **Run anyway** on Windows; on macOS, right-click the app and choose **Open**.

## Use it

1. **Pick a drive or folder.** Click **Scan** on a drive, choose **Scan folder…**, or drop a folder onto the window.

   ![Drive list](docs/screenshots/start.png)

2. **Explore.** The centre is the current folder; each ring is one level deeper. Point at a segment to see its contents in the sidebar. Click a folder to go in, click the centre to go up, or use the breadcrumb.

   | Point at a segment | Go into a folder |
   |---|---|
   | ![Hover](docs/screenshots/hover.png) | ![Drilled in](docs/screenshots/drilled.png) |

3. **Stage.** Drag a segment or row to the collector at the bottom, press `Delete` on it, use the `+` on a sidebar row, or right-click and choose **Stage for deletion**. Nothing is touched on disk yet. Click the collector to review the list.

   ![Collector](docs/screenshots/collector.png)

4. **Delete.** Choose **Trash** (default) or **Permanent**, then **Delete**. You get five seconds to cancel. The map updates in place; anything that fails (locked, no permission) is reported and stays.

   ![Countdown](docs/screenshots/countdown.png)

Right-click any item to show it in your file manager or open it.

## What it counts

- **Size on disk**: what deleting the item would actually free. Compressed, sparse and cloud-placeholder files count for what they occupy.
- **Hard links** are counted once. **Symlinks and junctions** are not followed. A scan stays on one drive.
- On a whole-drive scan, **free space** and **hidden space** (used space the scan could not see, such as protected system folders) are shown too.
- Drive roots, system folders and your home folder cannot be staged.

### Per system

- **Windows**: whole NTFS drives can use a **fast scan** that reads the Master File Table directly. It asks for administrator rights through UAC; decline and it falls back to a normal scan.
- **macOS**: give Disker **Full Disk Access** (System Settings → Privacy & Security) to see every folder. The start screen links there.
- **Linux**: files shared between Btrfs snapshots or reflinked copies are counted once per file, so totals can exceed what deleting would free.

## Build from source

Requires Rust (stable).

```sh
cargo build --release
```

On Linux, install the Wayland and xkbcommon headers first (`libwayland-dev libxkbcommon-dev` on Debian/Ubuntu). The binary is `target/release/disker` (`disker.exe` on Windows).

Debug builds include a headless renderer used for the screenshots above:

```sh
target/debug/disker --list-scenes
target/debug/disker --snap out.png --scene map --theme dark --settle
```

## License

MIT. See [LICENSE](LICENSE) and [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md). Built with [Rune](https://github.com/anomalyco/rune).
