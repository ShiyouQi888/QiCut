# QiCut third-party notices

## OpenFilm title templates and bundled display fonts

`crates/qicut-openfilm/src/QiCut-OpenFilm-Title-Library.json` embeds 76 hand-authored OpenFilm graphic title pages and their poster JPEGs; OpenFilm dedicates its built-in text library to the public domain under CC0 1.0. The `text` template also embeds OpenFilm's local font files and license notices: Smiley Sans (atelierAnchor) and ZCOOL KuaiLe (Google Fonts project), each under the SIL Open Font License 1.1. QiCut imports supported TTF/OTF faces into project-managed font storage and retains this notice; WOFF2 is not currently imported. Source JavaScript is not executed.

## OpenFilm camera/HDR input and display output transforms

`crates/qicut-project/QiCut-Color-Transforms/QiCut-in-*.ctf` bundles OpenFilm's named Rec.709, HLG, PQ, Apple Log, Sony S-Log3, ARRI LogC, Canon Log, Panasonic V-Log, Fujifilm F-Log, Nikon N-Log, DJI D-Log, and Blackmagic Film Gen 5 input transforms. `QiCut-out-rec709.ctf` bundles OpenFilm ColorDesk's default ACEScct-to-SDR-Rec.709 output transform (ACES 2.0, 100 nit, Rec.1886). These are converted through QiCut's bounded CTF importer and stored as project-managed LUTs when selected. The source files are from `packages/openfilm/src/color/transforms/` and remain under OpenFilm contributors' MIT license.

Copyright (c) 2026 OpenFilm contributors

MIT License

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.

## OpenFilm Canvas style and camera-move previews

`apps/qicut-desktop/QiCut-Assets/QiCut-Canvas-Style-*.webp` contains the 46 same-scene style preview images from OpenFilm's `studio/ui/src/components/canvas/styles/`. `QiCut-Canvas-Effect-*.webp` and `QiCut-Canvas-Effect-*-Frame-*.webp` contain the 17 camera-move stills and WebM-derived preview frames from `studio/ui/src/components/canvas/moves/`. These files are embedded in the native desktop executable and are used only in the Canvas material library. They are adapted from the MIT-licensed OpenFilm repository.

Copyright (c) 2026 OpenFilm contributors

MIT License

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.

## OpenFilm voice catalog metadata snapshot

`apps/qicut-mcp/src/QiCut-Voice-Catalog.json` contains a metadata-only snapshot of the voice entries in `packages/openfilm/library/voices.json`: provider and model IDs, voice IDs, names, descriptive fields, tags, and featured flags. QiCut omits all sample audio paths and files. The catalog data is adapted from OpenFilm contributors' MIT-licensed repository; provider names and voice identifiers remain associated with their respective providers.

Copyright (c) 2026 OpenFilm contributors

MIT License

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.

## OpenFilm audio, static stickers, and animated sticker templates

`crates/qicut-media/src/QiCut-OpenFilm-Audio-Library.json`, `QiCut-OpenFilm-Stickers-Library.json`, and `QiCut-OpenFilm-Animated-Stickers.json` contain metadata snapshots from OpenFilm's built-in library. OpenFilm states that its music, sound effects, and hand-authored animated sticker pages are dedicated to the public domain under CC0 1.0. Sticker PNG posters are Microsoft's Fluent Emoji and are distributed under the MIT License. The complete source license notice is also included at `crates/qicut-media/src/QiCut-OpenFilm-Library-LICENSE.md`. QiCut renders its bounded animated sticker templates as local SVG frames; it does not copy or execute the source HTML or JavaScript.

Copyright (c) Microsoft Corporation.

MIT License

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.

## Rust SVG rasterizer

The native animated sticker renderer uses the `resvg` and `usvg` Rust crates, dual-licensed under Apache-2.0 or MIT. The `tiny-skia` rasterizer is MIT-licensed. Their license texts and source distributions are provided by the crates in the QiCut Cargo dependency graph.

## OpenFilm picture-filter catalog and transform

crates/qicut-media/src/QiCut-OpenFilm-Filters.json is a metadata snapshot of the 66 built-in picture-filter presets in packages/openfilm/library/catalogs/filters.json. The native grade application follows packages/openfilm/src/color/adjust.mjs for matrix, saturation, and 17-sample curve interpolation. The catalog snapshot contains text metadata and paths only; it does not bundle the referenced preview images. The OpenFilm source package is MIT licensed.

Copyright (c) 2026 OpenFilm contributors

MIT License

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
## OpenFilm GradingTone color transform port

QiCut's native implementation of the OpenFilm GradingTone curve fitter is adapted from:

- `packages/openfilm/src/color/grading.mjs`
- `packages/openfilm/src/color/edit.mjs` (log-zone defaults and operation layout)

The shared kernel is maintained in `crates/qicut-color/src/qicut_color.rs` and is used by CTF/CLF GradingTone chain baking and the native color-wheel LUT path. It includes forward linear, log, and video styles; inverse GradingTone styles and the surrounding OpenFilm OCIO color-management pipeline are not included in this port.

Copyright (c) 2026 OpenFilm contributors

MIT License

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.

## OpenFilm color grading, FixedFunction, and ACES 2.0 ports

QiCut's native hue-curve implementation is adapted from OpenFilm's MIT-licensed OpenColorIO 2.6 ports:

- `packages/openfilm/src/color/bspline.mjs` (hue B-spline fitting and evaluation)
- `packages/openfilm/src/color/fixed-function.mjs` (HSY conversion)
- `packages/openfilm/src/color/grading.mjs` (`GradingHueCurve` evaluation)
- `packages/openfilm/src/color/aces2.mjs` (OpenFilm's OCIO 2.6 ACES 2.0 Output Transform adaptation, including per-display tone, chroma, and gamut table generation)

The shared Rust implementations are maintained in `crates/qicut-color/src/qicut_hue_curve.rs`, `qicut_fixed_function.rs`, and `qicut_aces_output.rs`. They cover the listed CTF/CLF styles, including ACESOutputTransform20Fwd/Inv. Those nine-parameter ACES operations compile display-specific tables and are sampled into the 65-cubed LUT used for imported chains. The native hue-curve path supports forward linear/log/video styles, explicit slopes, and optional `hsyTransform="none"`; native curves sample log-style HSY output into QiCut's SDR 3D LUT path.

Copyright (c) 2026 OpenFilm contributors

MIT License

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.

## OpenFilm RGB-curve transform port

QiCut's native GradingRGBCurve implementation is adapted from:

- packages/openfilm/src/color/bspline.mjs (RGB B-spline fitting and forward/reverse evaluation)
- packages/openfilm/src/color/grading.mjs (curve ordering and linear-style log-linear conversion)
- packages/openfilm/src/color/ctf.mjs (style, control-point, slope, and bypass parsing semantics)

The shared Rust implementation is maintained in crates/qicut-color/src/qicut_rgb_curve.rs and is used both by CTF/CLF chain baking and QiCut's native RGB-curve LUT path. It supports linear, log, and video forward/reverse styles, explicit slopes, and bypassLinToLog; CTF/CLF chains are sampled into a 65-cubed LUT and therefore remain approximate.

Copyright (c) 2026 OpenFilm contributors

MIT License

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
## MODNet Portrait alpha matting model

`crates/qicut-vision/models/QiCut-MODNet.onnx` is the pinned MODNet ONNX export published by Xenova at revision `fa2fa546052fba4c08921230a26cc69a333fca12`. QiCut bundles it for offline portrait-video alpha matting and verifies its 12,984,781-byte length and SHA-256 `25f165da9bfd30830a575f1f0490f1acd995975cb349bc02f3d79332e1fe5cf6` at build and runtime. The license is Apache-2.0; the full upstream license is included in `crates/qicut-vision/QiCut-MODNet-LICENSE.txt`.

## MediaPipe Selfie Segmenter landscape model

`crates/qicut-vision/models/QiCut-Person-Segmenter.tflite` is the exact 250,177-byte Selfie Segmenter landscape float16 v1 model bundled by OpenFilm as `person.tflite`. QiCut verifies its SHA-256 `490e9ea734313e0de10fa0cd9e3c6133e36ea4db2b7a49bde9ef019f72796b8e` at build and before inference. The model is Apache-2.0; its license text is included in `crates/qicut-vision/QiCut-Person-Segmenter-LICENSE.txt`.

QiCut mode 0 uses the MediaPipe Tasks ImageSegmenter CPU API and records model and runtime provenance. `qicut-mediapipe-vision` isolates the native ImageSegmenter C ABI behind a safe, single-threaded worker interface because the upstream Rust binding does not yet expose this task. The MediaPipe 0.10.35 Windows x64 wheel and runtime are hash-verified by the `mediapipe` loader on first use, then used locally; source frames are never sent to the runtime publisher.

## MediaPipe Face Landmarker model and native runtime

`crates/qicut-vision/models/QiCut-FaceLandmarker.task` is the bundled MediaPipe Face Landmarker model from Google's pinned storage URL. QiCut verifies its 3,758,596-byte size and SHA-256 `64184e229b263107bc2b804c6625db1341ff2bb731874b0bcc2fe6544e0bc9ff` at build and before first inference. The model and MediaPipe Tasks C API are Apache-2.0; the upstream license is included in `crates/qicut-vision/QiCut-MediaPipe-LICENSE.txt`.

QiCut uses the safe Rust `mediapipe` binding version `0.1.0` (Apache-2.0) and its pinned MediaPipe Tasks C API runtime `0.10.35`. The binding downloads the official Windows x64 PyPI wheel only on the first face-landmarker use, verifies the full wheel against SHA-256 `b08f001cf3c3cd0d88d9ed68f3368dc8a4913f568281a93117f083115aa672ba` with a 64 MiB response limit, extracts the DLL, and caches it under `%LOCALAPPDATA%\mediapipe-rs\0.10.35`. Subsequent processing is local; video frames are never sent to the model or runtime publisher.

Upstream source: https://huggingface.co/Xenova/modnet/tree/fa2fa546052fba4c08921230a26cc69a333fca12

## ViTMatte Small Composition 1K alpha refinement model

`QiCut` downloads `Xenova/vitmatte-small-composition-1k` at immutable revision `6bc1297f6140f055a227b6d2cfe8c093281f35d2` when video cutout mode 4 is first selected. The 103,885,865-byte ONNX model is verified against SHA-256 `bf28d2e0be2c073286e88d60ad649d7123da2749a2d99133fd1098d5887e0225` before local caching. OpenFilm's pinned export manifest labels this ONNX artifact Apache-2.0, while the same OpenFilm source tree includes ViTMatte's original Hust Vision Lab MIT license. Because the local sources do not explain whether the conversion changes the weights' licensing, QiCut preserves both notices and records both claims in provenance instead of silently treating them as interchangeable. The Apache-2.0 text is at `crates/qicut-vision/QiCut-ViTMatte-LICENSE.txt`; the original MIT notice is at `crates/qicut-vision/QiCut-ViTMatte-MIT-LICENSE.txt`.

Upstream source: https://huggingface.co/Xenova/vitmatte-small-composition-1k/tree/6bc1297f6140f055a227b6d2cfe8c093281f35d2

## Optional OpenFilm-compatible BiSeNet face parser

QiCut downloads `QiCut-FaceParser.onnx` on first use of FaceRetouch semantic quality mode from the upstream `yakhyo/face-parsing` release at `https://github.com/yakhyo/face-parsing/releases/download/weights/resnet18.onnx`. OpenFilm's pinned `vision-models.mjs` manifest identifies this artifact as MIT-licensed. QiCut verifies the exact 53,205,364-byte length and SHA-256 `0d9bd318e46987c3bdbfacae9e2c0f461cae1c6ac6ea6d43bbe541a91727e33f`, then stores it in the per-user QiCut vision cache. The model is not bundled in the QiCut repository; inference is local.

The upstream project identifies the model release under the MIT License. Copyright and authorship remain with the upstream contributors.

MIT License

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
