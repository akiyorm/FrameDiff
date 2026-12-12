<p align="center">
  <img src="assets/icon/PNG/Icon2.png" alt="FrameDiff logo" width="128">
</p>

# FrameDiff

FrameDiff is a Windows app for visually comparing images and videos. Use it to review different exports, compression settings, or versions of the same file.

## Preview

![FrameDiff comparing two JPEG images (Grand Teton and Yosemite) side by side at 76% zoom](assets/screenshots/framediff-preview.jpg)

The screenshot above shows two JPEG photos—the same side-by-side, stacked, and wipe comparison tools also work for videos with synchronized playback and frame-by-frame stepping.

Public domain photos by M. Nall (National Park Service) and Ted Wakabayashi. [Grand Teton](https://commons.wikimedia.org/wiki/File:Snake_River_Overlook_(54485399761).jpg) · [Yosemite](https://commons.wikimedia.org/wiki/File:Tunnel_view,_Yosemite.jpg)

## What it does

- Shows multiple files side by side, stacked, or in tabs. Wipe mode lets you drag a divider between two files.
- Keeps zoom and pan in sync across views. Choose Auto, Nearest, or Linear filtering when inspecting details.
- Plays and seeks through videos on a shared timeline. You can also step through frames, change playback speed, or mute audio.
- Shows media details such as resolution, frame rate, and codec.

Common image formats include PNG, JPEG, WebP, AVIF, BMP, and TIFF. Common video formats include MP4, MKV, WebM, MOV, and AVI. Video hardware decoding is used when supported.

## Limits

FrameDiff does not edit, convert, or export media. It does not generate difference images or calculate quality scores such as PSNR, SSIM, or VMAF.

## Install or run

FrameDiff is built for 64-bit Windows 10 and 11. See [Releases](https://github.com/akiyorm/FrameDiff/releases) for release notes and available downloads.

- **Installer.** Run the Windows setup file if one is available. The default folder is `%LOCALAPPDATA%\Programs\FrameDiff`.
- **Portable.** Keep `framediff.exe` and `libmpv-2.dll` in the same folder, then run `framediff.exe`.

To build from source on Windows, install Rust and Cargo, then run `cargo build --release --locked`. Put `libmpv-2.dll` next to `target\release\framediff.exe` before opening media.

## Quick start

1. Open two or more files with **Open**, drag them into the window, or paste files or an image with `Ctrl+V`.
2. Scroll to zoom and drag to pan. Press `W` to use the wipe divider.
3. For videos, press `Space` to play or pause, and `,` or `.` to step through frames. Press `F1` for all shortcuts.

## License

FrameDiff is released under the [MIT License](LICENSE). See [Third-Party Notices](THIRD_PARTY_NOTICES.txt) for bundled components and fonts.
