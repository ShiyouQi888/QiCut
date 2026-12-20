# QiCut Windows portable distribution

The QiCut workspace currently ships a native Windows x64 desktop package. macOS and Linux desktop installers are not available because the editor UI is Win32-specific.

## Build a package

Run from the QiCut workspace with the Windows MSVC Rust target installed:

```powershell
.QiCut-Package-Windows.ps1 -Offline
```

Omit `-Offline` to let Cargo use its normal dependency cache/network behavior. The script builds all locked release targets, verifies the pinned MODNet, Face Landmarker, Selfie Segmenter, and ONNX Runtime files, and creates:

- `QiCut-Distribution-Windows-x64\` with the native editor, CLI, MCP server, project initializer, bundled MODNet/ONNX Runtime files, API docs, skills, and model/runtime license texts.
- `QiCut-Portable-Windows-x64.zip` plus a SHA-256 checksum beside the workspace.

The package manifest hashes every payload file except its own manifest. This detects accidental corruption; it is not a publisher signature. Keep the package directory and ZIP as release artifacts, and review the checksums before distributing them.

Video cutout mode 0 uses the bundled, SHA-verified Selfie Segmenter model. Modes 0 and 4 may download the pinned MediaPipe native runtime wheel on first use; the loader verifies the wheel hash, caches the runtime locally, and receives no source video frames. Modes 2 and 4 download their pinned BiRefNet Lite and ViTMatte weights on first use. Downloaded bytes are not part of the portable package. Mode 4 also loads the bundled Face Landmarker model and uses bundled MODNet as its coarse portrait matte. Model notices include the mode 0 model's Apache-2.0 license and the export-manifest ViTMatte Apache-2.0 label plus the original Hust Vision Lab MIT license.

FFmpeg and FFprobe are external runtime dependencies. To include a Windows build, provide both executables and the exact license notice distributed with that build:

```powershell
.QiCut-Package-Windows.ps1 -Offline `
  -FfmpegBinDirectory 'D:\licensed-ffmpeg\bin' `
  -FfmpegLicenseFile 'D:\licensed-ffmpeg\LICENSE.txt'
```

QiCut copies those two executables and DLL dependencies from that directory into `media-tools\`; the launcher sets `QICUT_FFMPEG` and `QICUT_FFPROBE` to those files. The packager does not infer or change the FFmpeg build's LGPL/GPL terms, so only distribute binaries with their matching license and notices. Native microphone voice-over capture requires the configured Windows FFmpeg build to include the DirectShow `dshow` input device plus the standard `astats` and `ametadata` filters for live peak measurement; QiCut reports when capture cannot start. H.265 exports require an FFmpeg build with `libx265`; VP9 WebM exports require `libvpx-vp9` (and `libopus` for audio); ProRes 422 HQ/4444 exports require `prores_ks`. These optional encoders are not bundled separately and are available only when present in the configured FFmpeg build.

## Install and remove

Run `QiCut-Install-Windows.ps1` from the package directory to install for the current Windows user under `%LOCALAPPDATA%\Programs\QiCut` and create a Start menu shortcut. The installer verifies the package manifest, each file hash, path containment, and reparse-point absence before copying files. It never migrates or deletes project files. Existing installs must be removed before installing another package version; an update channel is not implemented yet.

Run the installed `QiCut-Uninstall-Windows.ps1` to remove the application. It checks the installation marker and hashes, removes only files recorded by the package manifest, and preserves user settings and projects. If an installed program file was changed, the uninstaller stops before deleting anything so the modified file remains available for review.

The editor starts through `QiCut-Start-Windows.ps1`, which prefers packaged FFmpeg tools and otherwise lets QiCut resolve the user's configured tools or `PATH`. `qicut-mcp.exe` is installed beside the editor for the AI workspace. The bundled system prompt, MCP API reference, skills, model license, and third-party notices are included with the package.
