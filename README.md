# PAPA-Sub

[فارسی](README.fa.md) · [Release notes](https://github.com/parsarp/PAPA-Sub/releases/tag/v0.2.0) · [Build checks](https://github.com/parsarp/PAPA-Sub/actions/runs/52756230744)

Generate English subtitles from speech with [TinyASR](https://github.com/dkaraush/tinyasr) and translate them into Persian with **MiLMMT**. After the model downloads, everything runs offline. Your videos and subtitles stay on your device.

## Download v0.2.0

[Windows 10/11 x64 (.exe, 113 MB)](https://github.com/parsarp/PAPA-Sub/releases/download/v0.2.0/PAPA-Sub-Windows-x64.exe) · [Ubuntu 22.04+ x64 (.deb, 69 MB)](https://github.com/parsarp/PAPA-Sub/releases/download/v0.2.0/PAPA-Sub-Ubuntu-amd64.deb) · [Linux x64 (.AppImage, 712 MB)](https://github.com/parsarp/PAPA-Sub/releases/download/v0.2.0/PAPA-Sub-Linux-x86_64.AppImage) · [SHA-256](https://github.com/parsarp/PAPA-Sub/releases/download/v0.2.0/SHA256SUMS)

The Windows installer is unsigned. On Ubuntu, use the DEB for automatic dependency setup. For AppImage, run [the setup script](scripts/setup-appimage.sh) once and make the file executable.

## Get started

- **Video** — Download TinyASR once (about 34 MiB). Drop videos or a folder into the queue. Enable **Generate Persian subtitles** to add a translation.
- **Existing subtitles** — Choose **Translate SRT** to select one or more English files without a video.
- For experimental Persian translation, download [MiLMMT 4B Q6_K](https://huggingface.co/mradermacher/MiLMMT-46-4B-v1.0-GGUF) once (2.97 GiB). Select **Start queue**. The translation is saved alongside the source, e.g. `film.milmmt.auto.fa.srt`.

**Auto** tries CUDA first and falls back to 1–6 CPU threads based on available processors. You can also select 2, 6 or 8 threads or use your custom setting. NVIDIA acceleration requires a compatible driver and CUDA Runtime and cuBLAS 12.8. Install these libraries separately for EXE and DEB.

Switch between English and Persian in the header. Settings include VTT and TXT export, word corrections and a separate video with selectable subtitles. Originals stay untouched.

## Build

Install Node.js 22.12+, stable Rust, CMake 3.22+, a C++17 compiler and [Tauri 2 prerequisites](https://v2.tauri.app/start/prerequisites/). On Ubuntu install FFmpeg. On Windows run `./scripts/windows-media.ps1` in PowerShell.

```sh
npm ci
npm run tauri -- build
```

[Installer workflow and tests](.github/workflows/installers.yml) · [Third-party notices](src-tauri/NOTICES.txt) · [Model weights](https://huggingface.co/TelegramMessenger/TinyASR/tree/0b8ad96c026b90e3d47e20fa2b3d7b0c87a68239)

For CUDA, also build `src-tauri/milmmt` in a separate CMake build directory with `-DGGML_CUDA=ON` and the CUDA Toolkit. Set `CMAKE_CUDA_ARCHITECTURES` for your GPU. Make the CUDA runtime and cuBLAS available to `papa-milmmt-cuda`. The app enables CUDA only after the executable detects a GPU.
