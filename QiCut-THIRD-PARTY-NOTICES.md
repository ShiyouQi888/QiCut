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

## OpenFilm GradingTone color-wheel port

QiCut's native implementation of the OpenFilm log-style GradingTone curve fitter is adapted from:

- `packages/openfilm/src/color/grading.mjs`
- `packages/openfilm/src/color/edit.mjs` (log-zone defaults and operation layout)

The adaptation is maintained in `crates/qicut-render/src/qicut_color_wheels.rs`. QiCut stores the RGB/master gains in its project model and samples the OpenFilm tone math into an SDR-domain 1D LUT. The surrounding OpenFilm OCIO color-management pipeline is not included in this port.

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

## OpenFilm hue-curve grading port

QiCut's native hue-curve implementation is adapted from OpenFilm's MIT-licensed OpenColorIO 2.6 ports:

- `packages/openfilm/src/color/bspline.mjs` (hue B-spline fitting and evaluation)
- `packages/openfilm/src/color/fixed-function.mjs` (HSY conversion)
- `packages/openfilm/src/color/grading.mjs` (`GradingHueCurve` evaluation)

The Rust adaptation is maintained in `crates/qicut-render/src/QiCutHueCurves.rs`. It retains all eight OpenColorIO hue-curve channels and samples their log-style HSY output into QiCut's SDR 3D LUT path.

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
