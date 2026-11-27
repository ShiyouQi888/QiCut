# QiCut third-party notices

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
