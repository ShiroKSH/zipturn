<img align="right" src="assets/drop.svg" width="228" alt="">

# Zipturn

A native Windows archive manager written in Rust. Drag a file straight to Explorer, or extract an archive and press `Ctrl+Z` to put the folder back the way it was.

[Download Zipturn.exe](https://github.com/ShiroKSH/zipturn/releases/latest/download/Zipturn.exe)  |  [Release notes and checksums](https://github.com/ShiroKSH/zipturn/releases/latest)  |  [На русском](README.ru.md)

[![Windows build and tests](https://github.com/ShiroKSH/zipturn/actions/workflows/windows.yml/badge.svg)](https://github.com/ShiroKSH/zipturn/actions/workflows/windows.yml)
[![Latest release](https://img.shields.io/github/v/release/ShiroKSH/zipturn?color=007665)](https://github.com/ShiroKSH/zipturn/releases/latest)
[![MIT license](https://img.shields.io/badge/license-MIT-41536b)](LICENSE)

Windows 11 x64. Portable, no installer. The executable is unsigned. Save it where you want to keep it before enabling Explorer integration.

## Try it in a minute

1. Open a ZIP, RAR or 7z archive. Double-click a folder, a nested archive, a text file or an image.
2. Drag a file to your desktop. Hold `Ctrl` to pick several files or `Shift` for a range. You can also copy with `Ctrl+C` and paste in Explorer.
3. For a full extraction, choose `Extract`. Review any conflicts. Existing files are skipped unless you confirm replacement.
4. Made a mistake? Keep Zipturn open and press `Ctrl+Z`. It restores replaced originals and removes the files it extracted. If an extracted file has been edited, the undo check stops.

Undo in Zipturn applies to `Extract`. Explorer handles copies made by dragging or pasting. Those copies use temporary disk space. Keep the app open until the transfer finishes.

## Everyday shortcuts

| Action | Keys |
| --- | --- |
| Open an archive or create a ZIP | `Ctrl+O` or `Ctrl+N` |
| Search the current folder and its descendants | `Ctrl+F` |
| Switch between folders and a flat list | `Ctrl+L` |
| Open a folder or preview the current file | `Enter` |
| Go up a level | `Backspace` |
| Test the archive by reading its contents | `Ctrl+T` |
| Choose where to extract | `Ctrl+Enter` |
| Undo the last extraction | `Ctrl+Z` |

To add Zipturn to the Windows `Open with` menu, choose `Explorer` in Zipturn. Registration is optional and applies to your Windows account. You can remove it from the same panel. Windows controls the default app.

## Format support

| Format | Browse and extract | Create |
| --- | --- | --- |
| ZIP | Yes, including password-protected ZIPs | Yes, unencrypted |
| RAR, RAR5, 7z | Unencrypted archives | No |
| TAR, TAR.GZ, TAR.BZ2, TAR.XZ, TAR.ZST | Yes | No |
| GZ, BZ2, XZ, ZST, CAB, ISO and others | Depends on the Windows codecs | No |

ZIP support is built in. Other formats use the copy of libarchive supplied with Windows. Codec support varies by Windows build and archive variant. Split archives are unsupported. Zipturn skips links and rejects unsafe or ambiguous paths. The current limits are 100,000 entries and 64 GiB unpacked on local drives.

`New ZIP → Compress project` respects `.gitignore` and skips common development files such as `.git`, `.env`, `node_modules` and `target`. Check the resulting file list before sharing it. This mode does not scan for secrets.

## Build and contribute

Install the MSVC C++ build tools, Windows SDK and Rust via rustup. The repository pins the toolchain.

```powershell
cargo build --release --locked
cargo test --release --locked
```

See [development notes](DEVELOPMENT.md) and [contributing](CONTRIBUTING.md). If an archive fails, [report the format and the tool that created it](https://github.com/ShiroKSH/zipturn/issues/new/choose). Please use [private reporting](SECURITY.md) for security issues.

Zipturn is available under the [MIT license](LICENSE). Dependencies retain their [own licenses](THIRD_PARTY_NOTICES.txt).
