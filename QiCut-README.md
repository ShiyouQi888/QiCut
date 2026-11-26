# QiCut

QiCut is a native Rust recreation of OpenFilm's video creation and editing workflows. The product target is complete feature parity across film authoring, review, editing, canvas, color, media, AI agents, plugins, and export. The implementation uses a native project format and renderer; it does not embed Chromium or WebView. MCP is a first-class interface shared by AI agents and the editing domain.

## Full-replication target

The current code is an early foundation, not a completed OpenFilm replacement. The subsystem-by-subsystem scope, native compatibility boundary, delivery gates, and acceptance criteria are tracked in [QiCut-OPENFILM-PARITY.md](QiCut-OPENFILM-PARITY.md).

## Current implementation

- Versioned project model with sequences, media and caption tracks, clips, timed WebVTT cues, persistent Review annotations, compositions, layers, and keyframe tracks.
- Native Canvas project model with multiple boards, typed notes, media references, groups, generation briefs, cut-order nodes, and directed edges; MCP provides revision-checked atomic board editing, ordered cut-to-timeline placement, and read-only Canvas resources. The Win32 Canvas workspace can switch/create/delete boards, create and drag note/media/cut cards, multi-select and connect nodes, group/ungroup selections with group dragging that carries member nodes, create and edit image-generation prompts/titles, edit notes, and send a cut node to the active sequence. The media list and Canvas cards show bounded, cached image/video thumbnails through one asynchronous queue. Generation providers, graph-driven generation, and board templates/history remain in progress.
- Structural validation for IDs, relative media paths, rational frame rates, clip ranges, and animation values.
- Revision-checked project mutations with a write-ahead transaction journal, an OS-backed transaction lock that permits the desktop and MCP to open one project together, durable undo/redo history (100 snapshots), and 10,000 persisted idempotency receipts.
- A stdio MCP server exposing project/timeline/history inspection, live native desktop selection context, offline local media-folder search, a bundled searchable CC0 sound-effect library with provenance-preserving take, asset registration and relinking, managed `.cube` LUT import/removal, clip add/move/split/trim/delete/duplicate, static layout, `clip.set_crop`, and `clip.set_anchor`, seven-value `clip.set_color_adjust`/`clip.copy_color_adjust`, typed visual effects including LUT3D, position/scale/anchor/rotation/opacity keyframes, native text keyframes and deterministic character/word/line typewriter split animation, audio gain and split-preserving fade envelopes, track create/reorder/delete and enable/mute/lock controls, WebVTT caption import/export and cue editing, undo/redo, composition create/delete, layer-content/layer-visual/layer-crop/layer-anchor/layer-delete, and keyframe editing, frame preview and rational-grid frame stepping, synchronous and asynchronous MP4 or alpha-capable MOV exports through render.start/get/cancel, with 4K and configurable 0.1–8x scaling.
- Read-only MCP resources expose the project summary, live native desktop selection context, sequence timelines, Review annotations, native compositions, render job status, the QiCut system prompt, and four built-in task skills. The CLI provides `qicut prompt`, `qicut skills`, and `qicut skill <name>` for non-MCP agents.
- A native Windows workbench built with Win32 controls and GDI, without browser or WebView runtime. It creates/opens projects, imports local media and WebVTT, displays searchable assets with asynchronous image/video thumbnails, clips, and caption cue blocks, supports selecting and relinking a stable media asset ID, drag-to-move, split/delete, `Ctrl+D` duplicate, `Ctrl+Z` undo, `Ctrl+Y` redo, arrow-key position nudges, video/audio/overlay/caption track creation, track selection/reordering, caption cue selection/deletion, empty-track deletion, quarter-second audio fade controls, previous/next-frame preview, H.264/AAC MP4 export with standard or 4K resolution, and transparent QTRLE/ARGB MOV export, and MP4 export of the selected clip's timeline range. The `CC0 SFX` toolbar menu browses the bundled sounds by category and asynchronously imports the selected effect with provenance before placing it on an editable audio track. Its Color inspector exposes temperature, tint, exposure, contrast, highlights, shadows, and saturation with reset; its Crop inspector adjusts the four inset edges; its Review workspace lists project notes and jumps to their time, creates point/range notes, edits, resolves/reopens, deletes, supports scrollable ordered replies with add/edit/delete, and lets users drag a frame region in the preview. Desktop and MCP clients can open the same project concurrently; edits refresh in the other client and `desktop.selection_context` exposes the live selection read-only. These edits use the same project store and undo history. It compiles but has not yet had manual interaction validation.
- The Animation inspector accepts exact numeric position, scale, anchor, rotation, and opacity values and selects Linear, Hold, or Bezier easing. Set writes a keyframe at the playhead; Static updates the base transform when that property has no keyframes. Anchor values are fitted-box-center-relative x,y pixel offsets bounded to ±65536. For a Bezier keyframe, switch the value field to edit `x1, y1, x2, y2` control points from 0 to 1. Scale values are relative to sequence dimensions, and all edits use the shared undoable project commands. MCP keyframes expose the same cubic-Bezier controls.
- The native preview also has Play/Pause and Space-key controls. A background worker reuses a prepared immutable render session and displays queued silent frames while the playhead follows rendered frames. It samples at up to 30 fps, but each frame is rendered separately through FFmpeg, so actual playback may be slower and has no audio monitoring. Real-time A/V playback remains future work.
- Bounded, network-disabled FFprobe/FFmpeg media services; `media.probe` inspects project media, `media.thumbnail` renders/reuses project-local PNGs, `media.waveform` returns cached audio amplitude bins, `media.import` probes and registers a managed copy, and `asset.relink` reconnects an existing stable asset ID to a probed local replacement while retaining earlier media for undo.
- A JSON-oriented `qicut doctor`, `qicut inspect`, and `qicut validate` command-line baseline.
- A deterministic FFmpeg render path for sequence previews and H.264/AAC MP4, 3840-pixel-wide 4K, configurable scaling, or lossless QTRLE/ARGB alpha-capable MOV export, shared by CLI, MCP, and desktop UI. Alpha export uses a transparent sequence background and retains AAC audio. Media clips support position, size, rotation, opacity, fitted-box-relative anchor offsets, contain/cover/fill fitting, position/scale/anchor/rotation/opacity and CSS brightness/contrast/saturation/hue/grayscale/invert keyframes, seven basic OpenFilm-style clip color values rendered with an SDR approximation, an ordered native brightness/contrast/saturation/gamma/hue/box-blur/Gaussian-blur plus OpenFilm 85%-white drop-shadow glow (with expanded transparent bounds) and brightness/contrast/saturate/grayscale/invert effect stack, and project-managed 3D `.cube` LUTs applied with tetrahedral interpolation. LUTs can be imported, applied, and unused entries removed from the native Effects inspector or managed through MCP. Audio gain and timeline-time fade envelopes run after playback-rate conversion and survive exact clip splits. Native compositions render text, shapes, image/video and nested-composition layers through temporary alpha-capable intermediates. Enabled caption tracks are rendered from temporary WebVTT files through FFmpeg's libass-backed subtitles filter.
- Project initializer for creating a new QiCut manifest.
- An OpenFilm `film.html` importer for media timeline markup and media styling. It converts local video, image, and audio clips, timing, speed, static CSS geometry, track states, disabled state, gain, local WebVTT caption tracks, clip-level `overrides` audio fades, and supported single-iteration keyframes for `translate`, `scale`, `rotate`, `opacity`, `--fx-ax`/`--fx-ay`, and CSS filter variables `--fx-brightness`, `--fx-contrast`, `--fx-saturate`, `--fx-hue`, `--fx-grayscale`, `--fx-invert`, `--fx-blur`, and `--fx-glow` (0..64 px) when referenced through the matching `filter()` function. Clip fade seconds round to milliseconds and remain in the timeline audio envelope after speed conversion and exact splits. Static CSS import supports blur, centered white OpenFilm drop-shadow glow, brightness, contrast, saturate, hue-rotate, grayscale, and invert. Animated blur and glow sample their curves at the render frame rate using FFmpeg runtime commands. Animation shorthand supports linear and bounded cubic-Bezier timing, zero or supported clip-relative delay, and multiple non-conflicting animations; omitted endpoint values inherit the static clip baseline. OpenFilm `left`/`top` and `width`/`height` remain static geometry; attempts to animate clip placement or box size receive migration diagnostics. DOM selector overrides and picture-opacity fades remain diagnosed rather than converted; scripts, iframes, remote caption sources, and other unsupported behavior are reported instead of executed or silently applied.

## Project setup

Create a project manifest in the current directory:

    cargo run -p qicut-mcp --bin qicut-init -- --project-dir . --name "My project"

The manifest is always named `QiCut.project.json`. Start the MCP server against it:

    cargo run -p qicut-mcp --bin qicut-mcp -- --project .\QiCut.project.json

Build the workspace:

    cargo build --workspace

Launch the native Windows editor:

    cargo run -p qicut-desktop --bin qicut-desktop -- .\QiCut.project.json

The desktop executable also has New and Open controls, so the manifest argument is optional.

Inspect the local runtime and a project:

    cargo run -p qicut-mcp --bin qicut -- doctor
    cargo run -p qicut-mcp --bin qicut -- prompt
    cargo run -p qicut-mcp --bin qicut -- skills
    cargo run -p qicut-mcp --bin qicut -- skill animation
    cargo run -p qicut-mcp --bin qicut -- open .\MyProject
    cargo run -p qicut-mcp --bin qicut -- inspect --project .\QiCut.project.json
    cargo run -p qicut-mcp --bin qicut -- validate --project .\QiCut.project.json
    cargo run -p qicut-mcp --bin qicut -- import-openfilm --film .\film.html
    cargo run -p qicut-mcp --bin qicut -- preview --project .\QiCut.project.json --sequence-id sequence_main --time-us 1000000
    cargo run -p qicut-mcp --bin qicut -- look --project .\QiCut.project.json --sequence-id sequence_main --from-us 0 --to-us 12000000 --count 12
    cargo run -p qicut-mcp --bin qicut -- render --project .\QiCut.project.json --sequence-id sequence_main
    cargo run -p qicut-mcp --bin qicut -- render --project .\QiCut.project.json --sequence-id sequence_main --from-us 3000000 --to-us 8000000
    cargo run -p qicut-mcp --bin qicut -- render --project .\QiCut.project.json --sequence-id sequence_main --4k
    cargo run -p qicut-mcp --bin qicut -- render --project .\QiCut.project.json --sequence-id sequence_main --alpha

The MCP server is launched by an MCP host. Point its command to the built `qicut-mcp` executable and pass the manifest with `--project`. The `QICUT_PROJECT` environment variable can be used instead. Do not run the stdio server as a regular interactive CLI; stdout is reserved for MCP protocol messages.

`qicut open` accepts a project directory or `QiCut.project.json`, loads the current project revision, then starts the sibling `qicut-desktop.exe` with the canonical manifest path. Set `QICUT_DESKTOP` if the desktop binary is elsewhere. It opens the native Win32 editor directly and does not start a browser.

`qicut look` uses the shared render engine to build a timestamp-labeled PNG contact sheet. Pass repeated `--time-us` values for exact moments, `--from-us` plus `--to-us` for a sampled range, or neither to sample the whole sequence. Without `--sequence-id`, it uses the first sequence. `--count` is limited to 1–200 frames; temporary frame files are removed after the contact sheet is committed to `exports/`.

`qicut render --alpha` exports to `exports/QiCut-export.mov` by default. The MCP `render.export` and `render.start` tools accept `alpha: true` with an `.mov` output name; omitted/false uses H.264/AAC `.mp4`. Alpha encoding uses FFmpeg's QTRLE encoder and ARGB pixel format. `qicut render --4k` outputs 3840 pixels wide while preserving aspect ratio; `--scale` accepts factors from 0.1 through 8 and overrides `--4k`. MCP uses `four_k` and optional `scale` fields; the native Export menu offers a 4K MP4 choice and a Selected Clip Range MP4 action.

`qicut render --from-us 3000000 --to-us 8000000` exports the half-open timeline interval `[3s, 8s)`; both endpoints are required and measured in integer microseconds. MCP `render.export` and `render.start` use the same `from_us`/`to_us` fields. The shared renderer trims and resets audio/video together, and returns the source `start_us` and output `duration_us`.

`qicut render --blur` enables centered temporal sampling (8 samples by default, 0.5-frame shutter). Tune it with `--samples 1..64` and `--shutter 0..1`; MCP `render.export` and `render.start` accept `motion_blur`, `samples`, and `shutter`. Transparent renders accumulate premultiplied alpha, while audio remains at the sequence sample rate. The result reports `motion_blur_samples` and `shutter`. `clip.set_blend_mode` and `layer.set_blend_mode` expose OpenFilm CSS blend modes to MCP while preserving other visual settings. All 17 modes render in the shared graph: 13 separable modes use alpha-aware compositing, while hue, saturation, color, and luminosity use a custom CSS Lum/Sat/SetLum/SetSat compositor expressed in FFmpeg `geq`. The native Inspector Blend tab can select every mode.

`QiCut-SYSTEM-PROMPT.md` and the four task guides in `QiCut-Skills/` are embedded into the CLI and MCP binary at build time. The MCP resources `qicut://guides/system-prompt`, `qicut://skills/index`, and `qicut://skills/{name}` expose the same versioned guidance without filesystem access from the AI host.

## Development sequence

1. Add project schema migrations and exercise recovery/file-lock behavior in an automated test suite; durable undo/redo and cross-process transaction locking use QiCut sidecar state files.
2. Continue media lifecycle work with proxy generation, indexing, GUI browsing, and complete cache management; probe/import/relink/thumbnail/waveform MCP flows, native media import/relink, timeline waveform display, project lifecycle, CLI diagnostics, and native frame rendering have initial implementations.
3. Persist and resume render jobs across restarts; finish clip/layer animation properties, audio mixing controls, and caption styling/word-level timing on top of the shared composition-aware render plan.
4. Complete the remaining native Edit workbench, then complete Canvas and the full Color workbench backed by the same domain commands as MCP.
5. Add advanced vision/audio/color tools, provider connections, skill installation/version management, plugins, community assets, desktop agents, and cross-platform release.

See [QiCut-OPENFILM-PARITY.md](QiCut-OPENFILM-PARITY.md), QiCut-ARCHITECTURE.md, QiCut-MCP-API.md, and QiCut-ENGINEERING-STANDARDS.md.
