# PAPA-Sub

[فارسی](README.fa.md) · [Release notes](https://github.com/parsarp/PAPA-Sub/releases/tag/v0.1.0)

Create **English subtitles** from English speech on Windows and Ubuntu. [TinyASR](https://github.com/dkaraush/tinyasr) runs locally on your CPU. Your videos and transcripts stay on your computer.

## Download v0.1.0

[Windows 10/11 x64 (.exe)](https://github.com/parsarp/PAPA-Sub/releases/download/v0.1.0/PAPA-Sub-Windows-x64.exe) · [Ubuntu 22.04+ x64 (.deb)](https://github.com/parsarp/PAPA-Sub/releases/download/v0.1.0/PAPA-Sub-Ubuntu-amd64.deb) · [Linux x64 (.AppImage)](https://github.com/parsarp/PAPA-Sub/releases/download/v0.1.0/PAPA-Sub-Linux-x86_64.AppImage) · [SHA-256](https://github.com/parsarp/PAPA-Sub/releases/download/v0.1.0/SHA256SUMS)

The Windows installer is unsigned. On Ubuntu, use the DEB for automatic dependency setup. For AppImage, run [the setup script](scripts/setup-appimage.sh) once and make the file executable.

## Get started

1. Select **Download model** once (about 34 MiB). After setup, you can work offline.
2. Drop videos or a folder into the queue. Subfolders are included.
3. Select **Start queue**. Each SRT appears beside its video.

Settings include VTT and TXT exports, timing, word corrections and a separate video with selectable subtitles. Originals stay untouched. Existing valid SRT files are reused. Keep videos with identical base names in separate folders.

Use **فارسی** or **English** in the header to switch the interface language. This does not translate subtitles.

## Build

Install Node.js 22.12+, stable Rust and [Tauri 2 prerequisites](https://v2.tauri.app/start/prerequisites/). On Ubuntu install FFmpeg. On Windows run `./scripts/windows-media.ps1` in PowerShell.

```sh
npm ci
npm run tauri -- build
```

[Installer workflow and tests](.github/workflows/installers.yml) · [Third-party notices](src-tauri/NOTICES.txt) · [Model weights](https://huggingface.co/TelegramMessenger/TinyASR/tree/0b8ad96c026b90e3d47e20fa2b3d7b0c87a68239)
