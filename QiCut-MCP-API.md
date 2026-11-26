# QiCut MCP API

**Status: first implementation slice.** MCP is the supported AI interface. Tool handlers call qicut-core and expose only implemented operations.

## Transport and project scope

- Local clients launch qicut-mcp over stdio.
- The host selects one project manifest using --project or QICUT_PROJECT. Tool calls carry project_id and the server rejects a mismatched ID.
- stdout carries MCP messages only. Diagnostics go to stderr.
- The server targets the current MCP specification and uses the official Rust RMCP SDK. Protocol compatibility must be exercised against supported hosts before release.

## Initial tools

| Tool | Effect |
|---|---|
| engine.capabilities | Read implemented and unavailable capabilities. |
| project.inspect | Read project identity, revision, sequences, registered media assets, 3D LUTs, and summary. |
| project.validate | Validate the current project and return structured diagnostics. |
| canvas.inspect | Read Canvas board summaries or one complete typed board. |
| canvas.create | Create an empty board through the shared undoable transaction. |
| canvas.delete | Delete a board while retaining at least one board per project. |
| canvas.edit | Apply a revision-checked, undoable batch of node/edge edits. |
| canvas.to_timeline | Place ordered media connected to a Canvas cut node onto a compatible timeline track. |
| project.import_openfilm | Convert root-level film.html media timelines, supported CSS visual keyframes, and clip-level audio fades to the current project with migration diagnostics; scripts and web pages are never executed. Replaces project content under revision checking. |
| timeline.inspect | Read a sequence's tracks, clips, and caption cues. |
| review.inspect | Read review notes by sequence, point/range time, and resolved state. |
| review.annotation.set | Create or update a time anchored note with an optional normalized frame rectangle. Uses the shared undoable project transaction. |
| review.annotation.delete | Delete a review note by ID through the shared undoable project transaction. |
| review.reply.set | Create or update an ordered reply in a review annotation thread through the shared undoable project transaction. |
| review.reply.delete | Delete a reply from a review annotation thread through the shared undoable project transaction. |
| media.probe | Probe one existing project-local media file with FFprobe and return typed stream metadata. |
| media.search_local | Search a caller-selected local directory offline and return bounded file paths for downstream import. |
| media.library_search | Search QiCut's bundled offline CC0 sound-effect catalog by English/Chinese name and tags. |
| media.library_take | Copy a selected CC0 sound effect into managed project media and retain source/license provenance. |
| media.thumbnail | Generate or reuse a bounded, aspect-ratio-preserving PNG for a registered image/video asset at a microsecond timestamp; returns the image to the AI host and stores it in QiCut's project-local thumbnail cache. Each requested edge is 1–4096 pixels; sources above 100 million pixels, render times over 60 seconds, and images over 16 MiB are rejected. |
| media.waveform | Decode a bounded audio source window and return cached normalized min/max/RMS amplitude bins for registered audio/video assets; requests cover at most 300 seconds and 1–60 bins per second. |
| media.import | Probe a local audio/video/image file, copy it into the project's managed media folder, and register it; a newly copied file is removed if the manifest mutation fails. |
| media.lut_import | Validate a local 3D `.cube` LUT (edge 2–33, at most 4 MiB), copy it under `media/luts/`, and register it through the undoable project transaction. |
| lut.remove | Remove an unused LUT registration. A LUT still referenced by any clip is protected; its managed file remains available for undo. |
| asset.relink | Probe a local replacement file and reconnect an existing stable asset ID. A content-addressed managed copy is committed under revision checking; earlier media files remain available for undo. The replacement kind must match the existing asset, and a duration change that invalidates clip ranges is rejected. |
| preview.render_frame | Render one frame through the sequence render graph and return PNG image content plus project-relative output metadata. |
| preview.step_frame | Render the previous or next frame on the sequence's rational frame-rate grid from a supplied timestamp. |
| render.export | Export one sequence to H.264/AAC MP4, or set `alpha: true` and use `.mov` for lossless QTRLE/ARGB with transparency; `four_k: true` renders 3840 pixels wide and `scale` accepts 0.1–8. Set both `from_us` and `to_us` to export the half-open timeline range `[from_us, to_us)` in integer microseconds. Set `motion_blur: true` for 8 temporal samples by default; `samples` accepts 1–64 and `shutter` accepts 0–1 frames (default 0.5). The result includes effective `motion_blur_samples` and `shutter`. Output stays inside the project exports directory. |
| render.start | Start an asynchronous MP4 or alpha-capable MOV export, optionally scaled, ranged, 3840 pixels wide, or with temporal motion blur (`motion_blur`, `samples`, `shutter`), pinned to the supplied project revision and return its job ID. |
| render.get | Read a render job's state, percentage, result, or error. |
| render.cancel | Cancel a queued/running job and discard its temporary output. |
| animation.inspect | Read native compositions, layers, and keyframe tracks. |
| animation.sample | Deterministically sample one typed keyframe track at composition-local time. |
| asset.register | Register an existing media file inside the project directory; rejects traversal and symlinks that resolve outside; does not copy, probe, or transcode media. |
| clip.add | Add a media or composition clip with explicit source and timeline ranges. |
| clip.trim | Change a clip's source in/out range. |
| clip.move | Set a clip's timeline start in integer microseconds; optionally snap either clip edge to nearby clip/caption boundaries with a bounded tolerance. Call timeline.inspect to confirm the final time. |
| clip.split | Split at an exact timeline/source time boundary, assign a new ID to the right clip, and preserve audio fade envelopes across the split. |
| clip.delete | Remove a clip from its track. |
| clip.duplicate | Copy a clip's source, timing, playback, audio, visuals, and keyframes to a new globally unique clip at a requested timeline start. |
| clip.set_visual | Set a media clip's static x/y position, dimensions, rotation, center-relative 2D anchor offset, opacity, rectangular crop inset, contain/cover/fill fit, and blend mode. |
| clip.set_crop | Set or reset only a clip's rectangular crop inset without replacing other visual properties. |
| clip.set_anchor | Set only a clip's 2D transform anchor offset from the fitted box center in pixels. |
| clip.set_blend_mode | Set one clip's `mix-blend-mode` independently from the rest of its visual settings. Values use OpenFilm CSS kebab-case names; all 17 modes render through the shared graph, with the non-separable HSL modes evaluated by the CSS Lum/Sat/SetLum/SetSat compositor. |
| clip.set_effects | Replace the ordered typed brightness, contrast, saturation, gamma, hue, box/Gaussian blur, OpenFilm CSS glow, CSS brightness/contrast/saturate/grayscale/invert, and 3D LUT effects without replacing clip layout. |
| clip.set_color_adjust | Atomically replace the seven OpenFilm-style basic clip-color values; zero is neutral, ranges are validated, and preview/export share QiCut's SDR approximation. |
| clip.copy_color_adjust | Copy only those seven basic values from one video/overlay clip to up to 1024 targets in one undoable transaction. |
| clip.set_keyframes | Set a timeline clip's position, scale, anchor, rotation, opacity, or CSS filter animation curve. Filter scalars are brightness/contrast 0..4, saturation 0..3, hue degrees ±36000, grayscale/invert 0..1. Anchor is a vector2 pixel offset from the fitted box center. |
| clip.set_state | Enable/disable a clip or set its linear audio gain; disabled clips still contribute to the sequence duration. |
| clip.set_audio_fades | Set fade-in and fade-out durations in timeline microseconds; project validation keeps the envelope within the original clip duration. |
| track.set_state | Enable/disable, mute/unmute, or lock/unlock a track. Disabled tracks are omitted from preview/export; locked tracks reject clip edits. |
| track.create | Add a video, audio, overlay, or captions track at a zero-based sequence index or append it. |
| track.move | Reorder a track within its sequence; this changes lane and visual stacking order without moving clips in time. |
| track.delete | Remove an empty track while retaining at least one track per sequence. |
| caption.set | Add or replace one caption cue with a unique ID and integer-microsecond bounds. |
| caption.delete | Remove one caption cue from a captions track. |
| caption.import_vtt | Parse up to 1 MiB of WebVTT text and replace a captions track's cues. Filesystem paths are not accepted. |
| caption.export_vtt | Return one captions track as WebVTT text. |
| history.inspect | Read whether undo/redo are available and the retained history depths. |
| history.undo | Restore the previous project snapshot with revision checking and atomic validation/save. |
| history.redo | Restore the most recently undone snapshot with revision checking and atomic validation/save. |
| composition.create | Create a native animation composition. |
| composition.delete | Delete a composition only when no timeline clip or nested composition layer references it. |
| layer.add | Add a typed text, shape, asset, or nested composition layer, including optional static transform settings. |
| layer.delete | Remove one composition layer and its keyframes through the shared undoable transaction. |
| layer.set_visual | Set a layer's position, dimensions, rotation, center-relative 2D anchor offset, opacity, rectangular crop inset, blend mode, and contain/cover/fill fit. |
| layer.set_crop | Set or reset only a composition layer's rectangular crop inset, preserving all other visual settings. Percentages are top/right/bottom/left of its fitted box, each within -100..100. |
| layer.set_anchor | Set only a composition layer's 2D transform anchor offset from its fitted box center in pixels. |
| layer.set_blend_mode | Set one native composition layer's `mix-blend-mode` independently from its other visual settings. All 17 CSS modes render through the shared graph, including the custom non-separable HSL compositor. |
| layer.set_content | Replace a native composition layer's typed text, shape, asset, or nested-composition content. |
| animation.set_keyframes | Replace keyframes for one typed animated property, including composition-layer anchor offsets and CSS filter properties (`filter_brightness`, `filter_contrast`, `filter_saturation`, `filter_hue_deg`, `filter_grayscale`, `filter_invert`, `filter_blur_px`, `filter_glow_px`). |
| animation.set_text_split | Set a deterministic text-layer typewriter reveal by character, word, or line, with forward/reverse/center/stable-random order and in/out direction. |
| animation.clear_text_split | Clear a text layer's split reveal configuration through the undoable project transaction. |

### Native split text animation

`animation.set_text_split` mutates one native composition text layer through the revision-checked undo journal. The required `animation` object contains `split` (`character`, `word`, or `line`), `preset` (`typewriter`), `start_us`, `stagger_us`, `order` (`forward`, `reverse`, `center`, or `random`), and `direction` (`in` or `out`). Times are integer microseconds on the composition clock. Character splitting keeps common combining marks, variation selectors, emoji modifiers, joined emoji, and regional-indicator pairs together; word splitting groups whitespace-delimited text and keeps unspaced CJK characters individually addressable. Random order is deterministic for a layer ID so repeated previews and exports match. A layer is limited to 2048 units and a 60-second maximum stagger. Call `animation.clear_text_split` to remove it. Text split animation and text-value keyframes cannot be active on the same layer. Preview and export sample the same interval schedule. Fade, rise, pop, blur, and drop split presets and OpenFilm DOM-selector overrides remain migration gaps.

Example `animation` payload:

```json
{
  "split": "character",
  "preset": "typewriter",
  "start_us": 250000,
  "stagger_us": 40000,
  "order": "forward",
  "direction": "in"
}
```

### OpenFilm CSS keyframe import

`project.import_openfilm` also reads a clip-level `overrides` entry without `at` and converts its `fade: [in, out]` seconds to the audio clip's timeline envelope; times are rounded to milliseconds, retained across speed changes and exact clip splits, and applied to an audio clip or a video's embedded audio. The current importer reports DOM selector overrides individually; the same fade's picture-opacity envelope is still not modeled. Fade values whose sum exceeds the clip's timeline duration are diagnosed and skipped. The importer bounds the raw overrides JSON at 1 MiB.

The importer converts single-iteration visual animation shorthand using `linear`, `ease`, `ease-in`, `ease-out`, `ease-in-out`, or a bounded `cubic-bezier(x1,y1,x2,y2)`. It accepts zero delay or `calc(var(--clip-length) - time)` delay, and can convert multiple comma-separated animations when they target different native properties. Supported keyframe properties are stage-space `translate` (`px`, `vw`, `vh`, or zero), multiplicative `scale`, `rotate` in degrees, `opacity`, paired `--fx-ax`/`--fx-ay` anchor offsets, and `--fx-brightness`, `--fx-contrast`, `--fx-saturate`, `--fx-hue`, `--fx-grayscale`, `--fx-invert`, `--fx-blur`, and `--fx-glow` (both 0..64 px). A filter custom property is animated only when the matching `filter()` function references `var(--fx-name)` in the clip's CSS filter declaration. Static CSS filter import supports `blur`, OpenFilm centered white `drop-shadow` glow, `brightness`, `contrast`, `saturate`, `hue-rotate`, `grayscale`, and `invert`. Animated blur and glow sample their easing curves at the render frame rate using FFmpeg runtime commands, with a combined one-million-command budget across each clip or composition render graph, including motion-blur branches. OpenFilm clip placement (`left`/`top`) and box dimensions (`width`/`height`) are static CSS geometry; attempts to animate them are diagnosed because OpenFilm animations transform the existing box. Missing 0% or 100% values inherit the static clip baseline. A delayed animation must use fill mode `both`; an animation ending before the clip must use `forwards` or `both`. Conflicting animations on the same native property, backwards fill, steps timing, repeated/alternate direction, and unsupported properties/settings return migration diagnostics. Preview and export evaluate imported curves through the same render graph.

### Cubic-Bezier keyframes

Both `clip.set_keyframes` and `animation.set_keyframes` accept the optional `bezier` object on a `QiCutKeyframe`. The control points belong to that keyframe's easing toward the next keyframe. Each coordinate must be finite and within `0..=1`; omit the object for `linear` or `hold`. Older Bezier keyframes without control points keep the symmetric ease-in/ease-out default.

Position, scale, and anchor keyframes use `{ "kind": "vector2", "x": ..., "y": ... }`; anchor coordinates are offsets in pixels from the center of the fitted clip or layer box and are limited to ±65536. Rotation, opacity, and filter properties use scalar values. Filter scalar bounds are brightness/contrast 0..4, saturation 0..3, hue degrees ±36000, grayscale/invert 0..1, and blur/glow 0..64 px. Blur and glow are sampled at the render frame rate; preview and export share the same schedule. An animated opacity value is the effective clip/layer opacity while the track is active. Anchor and filter tracks use the same local timeline clock and interpolation rules as other visual tracks and are evaluated by both frame preview and export.

```json
{
  "at_us": 500000,
  "value": { "kind": "scalar", "value": 0.75 },
  "easing": "bezier",
  "bezier": { "x1": 0.42, "y1": 0.0, "x2": 0.58, "y2": 1.0 }
}
```

### Basic clip color

`clip.set_color_adjust` accepts a full replacement object in the `color_adjust` field. Every field is optional inside that object and omitted fields become neutral; the current project model serializes all seven fields for predictable agent round trips. `clip.copy_color_adjust` copies those seven fields only; it does not copy the clip's ordered effects, LUTs, shared grade layers, or layout.

```json
{
  "temperature": 0,
  "tint": 0,
  "exposure": 0,
  "contrast": 0,
  "highlights": 0,
  "shadows": 0,
  "saturation": 0
}
```

Temperature, tint, contrast, highlights, shadows, and saturation accept `-100..100`; exposure accepts `-4..4` stops. Zero is neutral. The edit uses the shared revision/operation transaction and is undoable. QiCut's frame preview and export apply the same SDR FFmpeg approximation; this does not yet reproduce OpenFilm's ACEScct/OCIO colorimetry, shared grade layers, wheels, curves, or scopes. The separate 3D `.cube` LUT workflow is documented below.

Every project mutation requires project_id, expected_revision, and operation_id. Time fields use integer microseconds. A successful mutation returns the old/new revision and changed IDs. A stale revision or invalid project returns a structured error. The most recent 10,000 operation receipts persist in `QiCut-History.json` and deduplicate retries across restarts. After a receipt expires, its original expected revision is stale, so the operation cannot be applied twice. The native desktop and MCP server may open the same project together. `QiCut-Project.lock` serializes snapshot refresh/recovery and each durable transaction; snapshots refresh from disk, and a stale client receives `REVISION_CONFLICT`. Render tools also require an expected project revision; they do not mutate the manifest, and their output path/overwrite behavior is explicit.

`desktop.selection_context` reads the active native workspace, selected sequence, playhead, clip/caption/review/media/Canvas selection, project revision, and a freshness indicator. The desktop writes the project-local `QiCut-DesktopContext.json` atomically and refreshes its heartbeat every second. Context older than three seconds is reported as stale; it is read-only and does not change the project revision. The same snapshot is available through `qicut://projects/{project_id}/desktop-context`.

The server can open a parseable manifest that fails semantic validation so `project.inspect` and `project.validate` can report its state. Mutations validate the entire candidate project before saving; use the diagnostics to repair invalid manifests before editing. Up to 100 undo/redo snapshots persist in `QiCut-History.json`. Each commit first writes `QiCut-Transaction.json`; startup completes an interrupted commit only if the manifest matches the recorded base or candidate project. Corrupt or revision-mismatched history fails closed with a structured error rather than silently discarding undo state. A new edit after undo clears the redo branch. Software that ignores QiCut-Project.lock may still race a commit; already-present external manifest changes are rejected.

Use `history.inspect` to read `can_undo`, `can_redo`, `undo_depth`, and `redo_depth`. `history.undo` and `history.redo` take the standard `project_id`, `expected_revision`, and `operation_id` fields. The restored content gets a new, higher revision; inspect the mutation receipt before issuing another edit.

## Media thumbnail workflow

`media.thumbnail` takes a registered `asset_id`, a video timestamp in integer microseconds, and `max_width`/`max_height` bounds. For image assets use `time_us: 0`. The response includes the PNG as image content and structured cache metadata; it does not change the project revision. Thumbnail files and source-signature sidecars live in `cache/thumbnails/`. The cache is capped at 512 MiB and evicts the oldest complete entries first; concurrent FFmpeg thumbnail jobs are capped at two. Each requested edge is limited to 4096 pixels, source images/videos are limited to 100 million pixels, FFmpeg is restricted to local file/pipe protocols and a 60-second timeout, and inline PNGs are limited to 16 MiB.

`media.waveform` takes a registered `asset_id`, `[start_us, end_us)` source range, and `bins_per_second` from 1 through 60. It returns one normalized point per bin with minimum, maximum, and RMS amplitudes in `[-1, 1]`, plus the sample rate, source identity, project revision, and cache metadata. The requested range must contain at least one decoded sample at the selected resolution. Audio is decoded to bounded mono PCM; one request is limited to 300 seconds and 32 MiB of PCM, and cache records are limited to 8 MiB. Waveform analysis shares the two-job semaphore with thumbnail renders. Cached waveform records live under `cache/waveforms/`, use a source size/modification-time signature, and are evicted above 256 MiB. These tools do not mutate the project manifest.

```json
{
  "project_id": "qicut-demo",
  "asset_id": "voiceover_01",
  "start_us": 0,
  "end_us": 10000000,
  "bins_per_second": 20
}
```

Each returned point has `start_us`, `end_us`, `min_amplitude`, `max_amplitude`, and `rms_amplitude`. Use `project.inspect` first to obtain a registered asset ID, then request smaller windows when examining long recordings.

## Caption workflow

Create a captions track with `track.create`, then import its cue list with `caption.import_vtt`. Import replaces the track's existing cues and derives stable, project-safe cue IDs from the track ID and cue order.

```json
{
  "project_id": "qicut-demo",
  "expected_revision": 4,
  "operation_id": "caption-import-20261125-01",
  "sequence_id": "sequence_main",
  "track_id": "track_captions_1",
  "webvtt": "WEBVTT\n\n00:00:01.000 --> 00:00:02.500\nA timed caption.\n"
}
```

Use `caption.set` to add or replace a cue directly. Its `cue` object has `id`, `start_us`, `end_us`, `text`, and optional WebVTT `settings`, for example `line:85% position:50% size:80% align:center`; cue IDs follow the same 1–128 character project-wide ID rules as other objects. Settings are bounded and validated before they enter the project. `caption.delete` removes one cue. `caption.export_vtt` returns normalized WebVTT text, and `timeline.inspect` returns the native cue objects. Import/export preserves cue placement settings. NOTE, STYLE, and REGION metadata blocks and CSS `::cue` rules are not modeled. Re-export uses millisecond precision.

## Canvas workflow

Each QiCut project owns up to 100 versioned Canvas boards. Boards contain typed notes, registered asset references, groups, generation briefs, cut-order nodes, and directed edges. Node positions/sizes, parent groups, note versions, generation options and output asset IDs are validated with the whole project. Asset nodes and generation outputs refer to registered QiCut asset IDs; arbitrary filesystem paths are not accepted. `QiCutProject::empty` creates a `canvas_main` board, while older manifests that omit `canvases` remain readable.

Use `canvas.inspect` without `board_id` to list board IDs/names and node/edge counts, then pass a board ID to read its full data. `canvas.edit` applies 1–2000 operations as one project revision. Operations are `add_node`, `replace_node`, `delete_node`, `add_edge`, `delete_edge`, and `rename`. Deleting a node also removes attached edges; deleting a group clears its children’s parent references. A failed validation leaves the project unchanged. All edits share the durable undo/redo and idempotency transaction path.

```json
{
  "project_id": "qicut-demo",
  "expected_revision": 6,
  "operation_id": "canvas-edit-20261125-01",
  "board_id": "canvas_main",
  "edits": [
    {
      "operation": "add_node",
      "node": {
        "id": "idea_opening",
        "x_px": 80,
        "y_px": 120,
        "width_px": 320,
        "height_px": 180,
        "z_index": null,
        "parent_id": null,
        "created_by": null,
        "kind": {
          "kind": "note",
          "title": "Opening shot",
          "text": "Begin with the exterior wide shot.",
          "color": "yellow",
          "versions": []
        }
      }
    }
  ]
}
```

`canvas.to_timeline` reads the incoming edges of one cut node, orders them by edge `order` (ties retain board order), and appends one clip per connected asset or generation node with an active output. Video and audio clips use registered asset durations; still images default to three seconds and can use a caller-supplied duration from 1 ms to 10 minutes. The destination track must be unlocked and match the media kind. Unresolved generation nodes, notes/groups connected as cut inputs, unknown durations, and mixed track-incompatible media reject the whole operation. Clip IDs are stable for a given board, cut node, and input ordinal, so reapplying the same cut requires undoing/removing its prior clips first. The edit is atomic, revision-checked, undoable, and returns all inserted IDs.

```json
{
  "project_id": "qicut-demo",
  "expected_revision": 7,
  "operation_id": "canvas-cut-20261125-01",
  "board_id": "canvas_main",
  "cut_node_id": "cut_opening",
  "sequence_id": "sequence_main",
  "track_id": "track_video_1",
  "start_us": 0,
  "still_duration_us": 3000000
}
```

Generation nodes currently preserve a typed creative brief and optional provider/model/output metadata; they do not call a generation service. The Win32 Canvas workspace supports board management, note/media/cut cards, drag and multi-selection, group/ungroup with member-aware group dragging, node connections, note editing, image-generation prompt/title editing, bounded cached image/video thumbnails, and sending a cut node to the active sequence. The native UI authors image briefs but does not invoke providers. Provider execution, graph-based generation inputs, templates and board history remain future work. Board data can also be read through `qicut://projects/{project_id}/canvases/{board_id}`.

## Review annotation workflow

`review.inspect` reads project-persisted notes and their ordered replies and can filter by `sequence_id`, `at_us`, and `include_resolved`. Point notes match the exact microsecond timestamp; range notes match `[start_us, end_us)`. Each note may include a normalized `region` rectangle (`x`, `y`, `width`, `height`, all in 0..1, origin at the upper-left of the frame). `review.annotation.set` creates or replaces a complete annotation; `review.annotation.delete` removes it. `review.reply.set` creates or updates one reply under an annotation, and `review.reply.delete` removes a reply by ID. All mutations require `expected_revision` and `operation_id`, use the same durable undo/redo journal as timeline edits, and validate globally unique IDs and bounded reply text.

`preview.step_frame` accepts a sequence ID, an anchor timestamp in microseconds, and `previous` or `next`. It returns the adjacent timestamp on the sequence's rational frame grid and renders that frame as PNG. The call requires the current project revision and uses the shared preview/export graph. It reports a boundary error when no adjacent frame exists inside the sequence duration.

```json
{
  "project_id": "qicut-demo",
  "expected_revision": 12,
  "sequence_id": "sequence_main",
  "at_us": 2500000,
  "direction": "next",
  "output_name": "review-next-frame.png",
  "overwrite": true
}
```

```json
{
  "project_id": "qicut-demo",
  "expected_revision": 12,
  "operation_id": "review-note-20261125-01",
  "annotation": {
    "id": "review_logo_safe_area",
    "sequence_id": "sequence_main",
    "start_us": 2500000,
    "end_us": 4000000,
    "region": { "x": 0.72, "y": 0.04, "width": 0.2, "height": 0.16 },
    "body": "Keep the logo inside the title safe area.",
    "author": "editor",
    "resolved": false
  }
}
```

The project schema defaults a missing `review_annotations` array to empty when loading older QiCut manifests. Deleting a sequence removes its annotations in the same undoable mutation; importing replacement project content clears annotations attached to the replaced timeline.

`preview.render_frame` returns PNG image content to the caller. `render.export` performs a bounded synchronous FFmpeg render; `render.start` starts an asynchronous export, `render.get` reports FFmpeg's live timestamp-based percentage and terminal result/error, and `render.cancel` aborts the job. Jobs pin the project revision supplied at start, run only inside the MCP process, allow at most two active exports, and retain at most 100 terminal records; restart drops job state. Completed MP4 or MOV files are moved into place only after a successful render, while cancellation discards the temporary output. The default is H.264/AAC MP4; pass `alpha: true` with an `.mov` output name for lossless QTRLE/ARGB over a transparent sequence background. Set `four_k: true` for 3840-pixel-wide output or provide `scale` from 0.1 through 8; explicit `scale` overrides `four_k`. For a section render, supply both `from_us` and `to_us` as integer microseconds with `0 <= from_us < to_us <= sequence duration`; the exported interval is `[from_us, to_us)`, audio and video are trimmed and reset to zero together, and the result reports the original `start_us` plus rendered `duration_us`. For temporal motion blur, set `motion_blur: true` (8 samples by default), or set `samples` from 1 through 64 and `shutter` from 0 through 1 frame (default 0.5); samples are centered around each output frame and accumulated through the shared render graph. `samples: 1` or `shutter: 0` disables temporal accumulation. Audio remains at the sequence sample rate, transparent output uses premultiplied alpha during accumulation, and results report `motion_blur_samples` and the configured `shutter`. Alpha scaling uses premultiplied color to reduce edge halos. Timeline preview and export share the same validated render plan. Clips and composition layers store OpenFilm CSS `mix-blend-mode`; MCP exposes `clip.set_blend_mode` and `layer.set_blend_mode`. The renderer supports all 17 modes in the shared graph: 13 separable modes use alpha-aware source-over compositing, and the four non-separable HSL modes use the CSS Lum/Sat/SetLum/SetSat compositor. The native Win32 Inspector Blend tab can select all 17 modes and applies edits through the same undoable project command as MCP. Video and image clips support static position, size, rotation, opacity, contain/cover/fill fitting, position/scale/rotation/opacity keyframes, and typed color/blur effects and imported 3D .cube LUTs; animated transforms preserve the original layer center and split animation clock. Audio clips are mixed into the sequence and can apply timeline-time fade-in/fade-out curves after playback-rate conversion. Composition clips render native text, rectangle/ellipse/line, image/video, and nested composition layers with static transforms, position/scale/anchor/rotation/opacity and CSS filter keyframes, and text keyframe changes. Animated transforms reserve transparent canvases from keyed scale maxima and use a circumscribed bound for rotation so output dimensions remain stable; requests exceeding the 16,384-pixel layer bound fail before render. Nested compositions are rendered dependency-first to temporary alpha-preserving intermediates and cleaned up with the render plan. Cyclic nesting is rejected. Enabled caption tracks render as WebVTT subtitles through FFmpeg's libass-backed `subtitles` filter; the configured FFmpeg build must include that filter. Cue `line`, `position`, `size`, `align`, `vertical`, and forward-compatible token settings are imported, validated, stored, and exported. CSS `::cue`/STYLE, REGION definitions, translation, and a visual caption-style editor are not yet modeled. Effect values are bounded in project validation, and blur radius is additionally checked against fitted clip dimensions before rendering. Masks, keying, batch export, and AI effects are future work. See the [FFmpeg filter documentation](https://www.ffmpeg.org/ffmpeg-filters.html#subtitles-1) for the subtitle filter requirement.

## Offline local media catalog

`media.search_local` searches an absolute directory explicitly supplied by the caller. It makes no network requests, rejects UNC/network paths, skips symbolic links, and bounds traversal to depth 8 and 20,000 entries. The case-insensitive query is matched against the relative path; all whitespace-separated terms must match. `kind` is optional (`video`, `audio`, or `image`), and `limit` defaults to 25 with a maximum of 100. Results contain absolute `path`, `file_name`, `kind`, and `size_bytes`; `truncated` reports when a traversal boundary was reached. Pass a returned path as `source_path` to `media.import` to copy and register the selected file.

QiCut also bundles 20 offline CC0 sound effects from the OpenFilm built-in sound library. `media.library_search` searches their English/Chinese names, tags, and categories; `media.library_take` copies the chosen `library_asset_id` into project media and saves its `qicut://library/...` source and CC0 license on the asset. The native Win32 toolbar's **CC0 SFX** menu offers the same catalog and asynchronously takes the selected sound into the project and places it on an editable audio track. All paths are local and make no network requests. Built-in music, voice, stickers, images, video, and third-party providers remain unavailable.

## 3D `.cube` LUTs

`media.lut_import` accepts a local `.cube` file and stores a managed project copy. QiCut accepts a complete 3D table with `LUT_3D_SIZE` from 2 to 33, finite RGB entries, and optional `TITLE`, `DOMAIN_MIN`, and `DOMAIN_MAX`; 1D tables and files larger than 4 MiB are rejected. The returned `lut_id` is referenced from a clip's ordered effects, for example:

```json
{
  "kind": "lut3d",
  "lut_id": "warm_print"
}
```

Preview and export use FFmpeg's tetrahedral `lut3d` interpolation with a temporary copy pinned to the render session. `lut.remove` rejects tables still used by a clip. The native Effects inspector also offers `.cube` import, apply, and unused-entry removal. This first LUT path supports `.cube`; `.3dl`, `.clf`, `.ctf`, OCIO transforms, and a full LUT preview/workbench are not implemented yet.

## Read-only MCP resources

- `qicut://guides/system-prompt` — the bundled MCP-first QiCut collaboration instructions.
- `qicut://skills/index` — the list of built-in task guides.
- `qicut://skills/{name}` — `editing`, `animation`, `review`, or `media-render` workflow guidance.
- `qicut://projects/{project_id}/summary`
- `qicut://projects/{project_id}/sequences/{sequence_id}/timeline`
- `qicut://projects/{project_id}/review`
- `qicut://projects/{project_id}/compositions/{composition_id}`
- `qicut://jobs/{job_id}` (resource template)

The server lists resources for the project configured when QiCut MCP starts. Project reads return the current revision and JSON snapshots; render-job resources are process-local and disappear after restart. The system prompt and skills are embedded and versioned with the binary. Resources are read-only. All edits use revision-checked tools so the project store can validate changes and persist undo/redo and operation receipts.

