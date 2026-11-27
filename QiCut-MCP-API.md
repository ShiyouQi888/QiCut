# QiCut MCP API

**Status: first implementation slice.** MCP is the supported AI interface. Tool handlers call qicut-core and expose only implemented operations.

## Transport and project scope

- Local clients launch qicut-mcp over stdio.
- The host selects one project manifest using --project or QICUT_PROJECT. Tool calls carry project_id and the server rejects a mismatched ID.
- stdout carries MCP messages only. Diagnostics go to stderr.
- The server targets the current MCP specification and uses the official Rust RMCP SDK. Protocol compatibility must be exercised against supported hosts before release.

## Project plugin discovery

QiCut recognizes the OpenFilm project plugin layout under `skills/<plugin-id>/`: `openfilm.json`, optional `.mcp.json`, optional root `SKILL.md`, and optional declared nested `skills/<skill-name>/SKILL.md`. Discovery is read-only, rejects symlinks and traversal, limits metadata to 64 KiB per file / 8 MiB total, and caps scanning at 64 plugins / 256 root entries / 256 nested skill resources (64 per plugin). `plugin.list` and `plugin.inspect` expose only allowlisted metadata.

An HTTP server in `.mcp.json` is marked available only when its normalized HTTPS (or loopback HTTP) endpoint exactly matches a current-user QiCut service. The connector continues to use its local protected credential configuration; plugin-supplied headers are ignored. Stdio entries are reported unsupported without exposing command/arguments/environment. `package.json`, `index.html`, and `workbench` are presence/metadata only: QiCut has no plugin execution runtime or browser surface.

For plugin-declared remote tools, call `plugin.tools` with the plugin ID and exact server name, inspect the returned schema/description as untrusted remote data, then call `plugin.call` with the exact tool name and a JSON object. `plugin.call` resolves the manifest again, requires the endpoint to remain an exact configured-service match, and delegates to the same bounded connector path as `mcp.connector.call`. The remote tool may have external effects; do not call it unless requested or retry without checking its prior result.

## Initial tools

| Tool | Effect |
|---|---|
| engine.capabilities | Read implemented and unavailable capabilities. |
| plugin.list / plugin.inspect | Read bounded OpenFilm-shaped project plugin metadata, safe MCP connector matches, and declared skill names. These calls never enable or execute a plugin. |
| plugin.tools / plugin.call | Discover and call a tool from one HTTP MCP server declared by a project plugin. QiCut re-resolves its exact configured service and revalidates the remote tool before each call. |
| service.list | List user-configured HTTP services without exposing saved credentials. |
| service.call | Call one configured service under its fixed URL with JSON/text or multipart form data; import text/JSON or supported media responses. |
| mcp.connector.list | List fixed user-configured HTTP endpoints that may host MCP Streamable HTTP servers without making a network request. |
| mcp.connector.tools | Negotiate a remote MCP session and read its paginated tool catalog and input schemas. |
| mcp.connector.call | Revalidate and call one exact remote MCP tool through its configured endpoint. |
| mcp.connector.prompts / get_prompt | Discover prompt definitions, then retrieve one exact prompt with string-valued arguments. |
| mcp.connector.resources / resource_templates / read_resource | Discover resources and templates, then read one exact concrete resource URI. |
| qicut://projects/{project_id}/plugins-index and /plugins/{plugin_id} | Read the project plugin index or one validated manifest; nested plugin skill resources expose only declared `SKILL.md` files. HTML, package scripts, stdio commands, arbitrary headers, and Workbench code are never exposed or executed. |
| audio.transcribe | Extract speech from one registered audio/video asset, send it to an OpenAI-compatible configured service, and return transcript text, word/segment timing, and source-relative WebVTT. |
| audio.voice_catalog | Search the bundled OpenFilm TTS voice snapshot by provider/model, language, gender, tags, featured status, or text. |
| audio.synthesize | Generate a voice-over through an OpenAI-compatible configured service, import the returned audio, and retain prompt/provider/model/voice provenance. |
| image.generate | Generate a raster image or edit registered image references through an OpenAI-compatible service, then import and retain prompt/provider/model/options provenance. |
| project.inspect | Read project identity, revision, sequences, registered media assets, 3D LUTs, summary, and any automatic legacy-schema migration report. |
| project.validate | Validate the current project and return structured diagnostics. |
| canvas.inspect | Read Canvas board summaries or one complete typed board. |
| canvas.create | Create an empty board through the shared undoable transaction. |
| canvas.delete | Delete a board while retaining at least one board per project. |
| canvas.edit | Apply a revision-checked, undoable batch of node/edge edits. |
| canvas.generate_image | Execute an image generation brief using a configured image service and link the imported asset back to its Canvas node. |
| canvas.to_timeline | Place ordered media connected to a Canvas cut node onto a compatible timeline track. |
| project.import_openfilm | Convert root-level film.html media timelines, supported CSS visual keyframes, and clip-level picture/audio fades to the current project with migration diagnostics; scripts and web pages are never executed. Replaces project content under revision checking. |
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
| audio.loudness_analysis | Measure the rendered sequence mix or timeline range using EBU R128 integrated LUFS, loudness range, and true peak; this does not mutate the project. |
| media.import | Probe a local audio/video/image file, copy it into the project's managed media folder, and register it; a newly copied file is removed if the manifest mutation fails. |
| media.lut_import | Import validated 3D `.cube` LUTs or bake supported ordered CTF/CLF transform chains into project-managed `.cube` files. Edges 2–129 are accepted; source files are bounded to 64 MiB. |
| lut.remove | Remove an unused LUT registration. A LUT still referenced by any clip is protected; its managed file remains available for undo. |
| asset.relink | Probe a local replacement file and reconnect an existing stable asset ID. A content-addressed managed copy is committed under revision checking; earlier media files remain available for undo. The replacement kind must match the existing asset, and a duration change that invalidates clip ranges is rejected. |
| preview.render_frame | Render one frame through the sequence render graph and return PNG image content plus project-relative output metadata. |
| color.scopes.inspect | Analyze a graded sequence frame or isolate one visual clip with optional clip_id; return bounded RGB/luma histograms, waveform, RGB parade, BT.709 vectorscope, IRE, clipping, white-balance, saturation, and skin-line measurements. |
| preview.step_frame | Render the previous or next frame on the sequence's rational frame-rate grid from a supplied timestamp. |
| render.preset.create | Save a durable project-scoped export preset for alpha mode, size, range, motion blur, and loudness options. |
| render.preset.list | List saved export presets and their settings. |
| render.preset.update | Replace an existing preset's name and complete render settings. |
| render.preset.delete | Delete a preset without affecting queued jobs. |
| render.export | Export one sequence to H.264/AAC MP4, or set `alpha: true` and use `.mov` for lossless QTRLE/ARGB with transparency; `four_k: true` renders 3840 pixels wide and `scale` accepts 0.1–8. Set both `from_us` and `to_us` to export the half-open timeline range `[from_us, to_us)` in integer microseconds. Set `motion_blur: true` for 8 temporal samples by default; `samples` accepts 1–64 and `shutter` accepts 0–1 frames (default 0.5). Set `loudness_lufs` from -70 to -5 to normalize audio; the result includes before/after EBU R128 measurements and `within_target`. Output stays inside the project exports directory. |
| render.start | Add one durable asynchronous MP4 or alpha-capable MOV export to the project FIFO queue, pinned to the supplied project revision. |
| render.start_preset | Start an asynchronous render using the exact settings of a saved preset; supply sequence, output name, revision, and overwrite policy per job. |
| render.batch.start | Atomically validate and queue 1–20 exports using one or more saved presets at a shared project revision. |
| render.batch.get | Read aggregate progress and the individual jobs for a batch. |
| render.batch.cancel | Cancel the queued and running jobs that remain in a batch. |
| render.get | Read a durable render job's state, percentage, result, or error. |
| render.list | List this project's retained render jobs, including jobs interrupted by an MCP restart. |
| render.resume | Rerun an interrupted, failed, or cancelled job from its pinned project snapshot and saved settings; provide `overwrite: true` to replace an existing output. |
| render.cancel | Cancel a queued/running job and retain its snapshot for a later resume. |
| animation.inspect | Read native compositions, layers, and keyframe tracks. |
| animation.sample | Deterministically sample one typed keyframe track at composition-local time. |
| clip.animation.sample | Deterministically sample one clip keyframe track at segment-local time; automatically applies the retained animation offset after a split. |
| asset.register | Register an existing media file inside the project directory; rejects traversal and symlinks that resolve outside; does not copy, probe, or transcode media. |
| clip.add | Add a media or composition clip with explicit source and timeline ranges; optional `audio_pan` is -1 (left) through 0 (center) to 1 (right). |
| clip.trim | Change a clip's source in/out range. |
| clip.set_playback_rate | Set rational playback speed from 0.1× to 100× while keeping the clip source range and timeline start; the command retimes the clip duration, visual keyframes, and fade envelope in one revision. |
| clip.move | Set a clip's timeline start in integer microseconds; optionally snap either clip edge to nearby clip/caption boundaries with a bounded tolerance. Call timeline.inspect to confirm the final time. |
| timeline.move_clips | Atomically set exact timeline start times for up to 999 clips in one sequence; all target tracks must be unlocked and the final project is validated before the revision-checked, undoable commit. |
| timeline.delete_clips | Atomically delete up to 999 clips from one sequence; every target track must be unlocked, and the revision-checked operation can be undone. |
| timeline.ripple_delete_clips | Atomically remove up to 999 clips and close their time spans on affected unlocked tracks; other tracks stay in place, and spans crossing unselected clips are rejected. |
| timeline.duplicate_clips | Atomically clone up to 999 clips in one sequence with caller-supplied unique IDs and exact starts; each source must be on an unlocked track, and all clip properties and animation tracks are retained. |
| clip.split | Split at an exact timeline/source time boundary, assign a new ID to the right clip, and preserve audio and picture fade envelopes across the split. |
| clip.delete | Remove a clip from its track. |
| clip.duplicate | Copy a clip's source, timing, playback, audio, visuals, and keyframes to a new globally unique clip at a requested timeline start. |
| clip.set_visual | Set a media clip's static x/y position, dimensions, rotation, center-relative 2D anchor offset, opacity, rectangular crop inset, contain/cover/fill fit, and blend mode. |
| clip.set_crop | Set or reset only a clip's rectangular crop inset without replacing other visual properties. |
| clip.set_mask | Set or clear a typed static linear, mirror, ellipse, rect, star, or heart mask, including inversion, feather, and rounded-rect radius. |
| clip.set_mask_fade | Set or clear static edge fades on a timeline clip; choose top/right/bottom/left sides and a 0.5..50% fade size. |
| clip.set_mask_stroke | Set or clear a colored inside/center/outside outline on a geometric clip mask. |
| clip.set_anchor | Set only a clip's 2D transform anchor offset from the fitted box center in pixels. |
| clip.set_blend_mode | Set one clip's `mix-blend-mode` independently from the rest of its visual settings. Values use OpenFilm CSS kebab-case names; all 17 modes render through the shared graph, with the non-separable HSL modes evaluated by the CSS Lum/Sat/SetLum/SetSat compositor. |
| clip.set_effects | Replace the ordered typed brightness, contrast, saturation, gamma, hue, box/Gaussian blur, OpenFilm CSS glow, colored/offset CSS drop-shadow, CSS brightness/contrast/saturate/grayscale/invert, four-channel RGB curves, eight OpenFilm hue curves, a chroma key with RGB color/similarity/blend, and 3D LUT effects without replacing clip layout. |
| clip.set_color_adjust | Atomically replace the seven OpenFilm-style basic clip-color values; zero is neutral, ranges are validated, and preview/export share QiCut's SDR approximation. |
| clip.set_color_wheels | Replace shadows/midtones/highlights RGB/master gains in one undoable transaction; preview/export share the OpenFilm GradingTone curve port sampled into QiCut's SDR domain. |
| clip.copy_color_adjust | Copy only those seven basic values from one video/overlay clip to up to 1024 targets in one undoable transaction. |
| clip.set_keyframes | Set a timeline clip's transform, mask, opacity, or CSS filter animation curve. Mask position/size use vector2 percentages; mask rotation is -180..180 degrees and feather/radius are 0..100. A geometric mask is required; radius is rectangle-only and feather excludes star/heart. |
| clip.set_state | Enable/disable a clip, set linear audio gain (0..100), or set stereo audio pan (-1..1); disabled clips still contribute to sequence duration. |
| clip.set_audio_fades | Set fade-in and fade-out durations in timeline microseconds; project validation keeps the envelope within the original clip duration. |
| clip.set_visual_fades | Set picture opacity fade-in and fade-out durations in timeline microseconds; preview and export sample the same envelope. |
| track.set_state | Enable/disable, mute/unmute, or lock/unlock a track. Disabled tracks are omitted from preview/export; locked tracks reject clip edits. |
| track.create | Add a video, audio, overlay, or captions track at a zero-based sequence index or append it. |
| track.move | Reorder a track within its sequence; this changes lane and visual stacking order without moving clips in time. |
| track.delete | Remove an empty track while retaining at least one track per sequence. |
| caption.set | Add or replace one caption cue with a unique ID and integer-microsecond bounds. |
| caption.word_timing | Set or clear ordered inline WebVTT word timestamps on one cue, using exact Unicode text tokens and millisecond precision. |
| caption.set_styles | Replace WebVTT STYLE block contents for one captions track without changing cues or other metadata; preview/export applies the native CSS-to-ASS subset. |
| caption.set_visual_style | Set typed caption font family/size, text/background/outline colors, font weight, italic, underline, strike, and outline width; replaces only QiCut's generated `::cue` override and preserves user-authored STYLE rules. |
| caption.translate | Translate a captions track through a configured chat completion service and create a new language track with original timing and styling. |
| caption.delete | Remove one caption cue from a captions track. |
| caption.import_vtt | Parse up to 1 MiB of WebVTT text and replace a captions track's cues and file-level metadata. Optional `language` and `label` preserve OpenFilm track attributes. Filesystem paths are not accepted. |
| caption.export_vtt | Return one captions track as WebVTT text plus its optional `language` and `label` metadata. |
| nle.import_edl | Import one straight-cut CMX 3600 track with an explicit FCM mode using registered project assets; drop-frame is supported at 30000/1001 and 60000/1001 fps. Creates all clips in one revision-checked, undoable transaction. External reel names require an explicit `reel_asset_map`. |
| nle.import_fcpxml | Import one FCPXML 1.10 sequence into an existing QiCut sequence. Maps registered assets and primary/connected lanes to existing QiCut tracks; imports supported static position/scale/rotation, opacity, audio gain and retimes; all clips across tracks commit in one revision-checked, undoable transaction. XML media URLs are never followed. |
| nle.export_edl | Write one supported video/overlay or audio track as CMX 3600 EDL under `exports/`; uses drop-frame for 30000/1001 and 60000/1001 fps and non-drop otherwise. Returns EDL text, timecode mode, event count, nominal frame rate, output path, and loss diagnostics. The output filename must be new and end in `.edl`. |
| nle.export_fcpxml | Export one sequence as editable FCPXML 1.10 with linked local media. Supports native/nested compositions by rendering companion alpha-capable MOVs, plus multitrack video/audio, transforms, opacity, clip retiming, audio gain/fades, and caption cues as Basic Title clips where representable. Returns FCPXML text, companion media paths, counts, timecode mode, output path, and diagnostics; output must be a new `.fcpxml` file. |
| history.inspect | Read whether undo/redo are available and the retained history depths. |
| history.undo | Restore the previous project snapshot with revision checking and atomic validation/save. |
| history.redo | Restore the most recently undone snapshot with revision checking and atomic validation/save. |

| composition.create | Create a native animation composition. |
| composition.delete | Delete a composition only when no timeline clip or nested composition layer references it. |
| layer.add | Add a typed text, shape, asset, or nested composition layer, including optional static transform settings. |
| layer.delete | Remove one composition layer and its keyframes through the shared undoable transaction. |
| layer.set_visual | Set a layer's position, dimensions, rotation, center-relative 2D anchor offset, opacity, rectangular crop inset, blend mode, and contain/cover/fill fit. |
| layer.set_crop | Set or reset only a composition layer's rectangular crop inset, preserving all other visual settings. Percentages are top/right/bottom/left of its fitted box, each within -100..100. |
| layer.set_mask | Set or clear a typed static mask on a composition layer with the same shapes and parameters as `clip.set_mask`. |
| layer.set_mask_fade | Set or clear static edge fades on a composition layer using the same edge model as `clip.set_mask_fade`. |
| layer.set_mask_stroke | Set or clear a colored inside/center/outside outline on a geometric composition-layer mask. |
| layer.set_anchor | Set only a composition layer's 2D transform anchor offset from its fitted box center in pixels. |
| layer.set_blend_mode | Set one native composition layer's `mix-blend-mode` independently from its other visual settings. All 17 CSS modes render through the shared graph, including the custom non-separable HSL compositor. |
| layer.set_content | Replace a native composition layer's typed text, shape, asset, or nested-composition content. |
| animation.set_keyframes | Replace keyframes for one typed animated property, including composition-layer anchor offsets, mask parameters (`mask_position`, `mask_size`, `mask_rotation_deg`, `mask_feather_percent`, `mask_radius_percent`), and CSS filter properties. |
| animation.set_text_split | Set one of OpenFilm's fade, rise, pop, blur, typewriter, or drop presets on a native text layer, split by character, word, or line. |
| animation.clear_text_split | Clear a text layer's split reveal configuration through the undoable project transaction. |

### NLE handoff

`nle.export_edl` exports one sequence track per call using CMX 3600 timecode. It accepts 24, 25, 30, 50, 60, 24000/1001, 30000/1001, and 60000/1001 fps; exact 30000/1001 and 60000/1001 sequences use SMPTE drop-frame labels and the other rates use non-drop labels. The timecode formatter applies the 2-frame or 4-frame minute drop, skips those labels at non-tenth minutes, and keeps the 10-minute/hour boundaries continuous. Output is limited to 999 events. Video and overlay tracks require video assets; audio tracks accept audio or video assets with audio. Disabled clips are omitted and listed in diagnostics. The exporter rejects disabled/muted tracks, still images, nested QiCut compositions, non-1× playback, overlapping enabled clips, invalid time ranges, and unsupported frame rates instead of writing a misleading edit list. Each event includes QiCut clip/asset IDs and the project's relative media path as comments; the receiving NLE may still require manual relinking. CMX 3600 does not carry QiCut transforms, grading, effects, fades, keyframes, transitions, or native compositions. Such clip properties are reported as losses. Existing export files are never overwritten.

`nle.import_edl` accepts up to 2 MiB of CMX 3600 text for one video/overlay or audio track. It requires an explicit `FCM: DROP FRAME` or `FCM: NON-DROP FRAME` declaration, a supported sequence frame rate, straight cuts (`C`), increasing event numbers, 1× source/record durations, and non-overlapping record ranges. Drop-frame imports are accepted only when the sequence rate is exactly 30000/1001 or 60000/1001; timecode labels must use semicolons, and skipped `;00`/`;01` or `;00`–`;03` labels at non-tenth minutes are rejected. Conversion subtracts the cumulative dropped labels before mapping frames to QiCut microseconds. QiCut EDLs resolve media by their `QiCut ASSET ID` comments; for EDLs from another editor, provide `reel_asset_map` from each reel name (up to 8 ASCII characters) to a registered QiCut asset ID. All mapped media must exist in the project, fit the selected track, and contain the requested source range. Pass a fresh `clip_id_prefix`; new IDs use `<prefix>-<event number>`. The selected target track must be enabled and unlocked, and imported events may not overlap its enabled clips. Unsupported FCM modes, transitions, retimes, still images, compositions, and mixed audio/video events are rejected. A successful import becomes one undoable project revision; the response contains created IDs, reel bindings, drop-frame mode, and loss diagnostics. The importer does not read EDL-referenced filesystem paths or copy media.

`nle.import_fcpxml` accepts up to 4 MiB of XML, at most 999 media clips, and exactly one FCPXML 1.10 sequence. Its frame rate and dimensions must match the target QiCut sequence. Existing QiCut assets are resolved through `com.qicut.asset-id` metadata or an explicit `asset_map` keyed by FCPXML asset resource ID; FCPXML URLs are never opened. Map `primary_video`, `primary_audio`, `video_lane_<n>`, and `audio_lane_<n>` to existing enabled/unlocked destination tracks. Multiple source lanes may share a destination when the resulting clips satisfy QiCut timeline invariants. It imports registered video, image, and audio assets, timeline/source ranges, two-point linear retimes, clip enable state, static video opacity, static dB audio gain, and static position/scale/rotation when source dimensions are known. Transform scale is baked into an integer pixel box; fractional dimensions are rounded with a diagnostic. Titles, transitions, animated gain/transforms, crop, and other adjustments are omitted with diagnostics. DTDs are not loaded, internal subsets/custom entities are rejected, and parser bounds limit input to 40,000 elements and 128 nesting levels. All clips across mapped tracks commit in one atomic, undoable revision; existing-track overlaps and project invariants are validated before commit.

`nle.export_fcpxml` writes one editable FCPXML 1.10 project for a selected sequence. It resolves registered assets inside the QiCut project, probes their streams, and links original files by file URL. Native compositions and their nested composition dependencies are rendered through QiCut's shared compositor as alpha-capable QTRLE/ARGB MOV companion files under `exports/`; the response returns each companion's relative path, and those files must remain beside the FCPXML project. Composition clips remain editable in FCP as media clips, while their internal layers are baked into the rendered media. The lowest video lane becomes the primary storyline, with gaps filled where needed; other video/overlay and audio clips are connected on separate lanes. It preserves supported source ranges and rational retiming, static position/size/rotation/opacity, clip enable state, audio gain and fades, and emits caption cues as editable Basic Title clips. It selects drop-frame timecode for exact 30000/1001 and 60000/1001 fps sequences. The returned `diagnostics` list identifies settings that FCPXML Basic Titles or the exporter cannot preserve, including picture fades, crop/masks, non-center anchors, blend/grade/effects, animation, audio pan, and WebVTT placement/CSS/inline formatting. The output must be a new plain filename ending in `.fcpxml`; the XML is written atomically under `exports/` and existing files are never overwritten. If export fails, newly rendered companion files are cleaned up.

### Native split text animation

`animation.set_text_split` mutates one native composition text layer through the revision-checked undo journal. The required `animation` object contains `split` (`character`, `word`, or `line`), `preset` (`fade`, `rise`, `pop`, `blur`, `typewriter`, or `drop`), `start_us`, `order` (`forward`, `reverse`, `center`, or `random`), and `direction` (`in` or `out`). Optional `stagger_us` defaults to 40000 microseconds, except typewriter uses 60000; pass zero to start all units together. Optional `duration_us` overrides the preset's per-unit duration; zero or omission selects its default: fade/rise/drop 500000, pop 450000, blur 600000, and typewriter 10000 microseconds. Times are integer microseconds on the composition clock. Character splitting keeps common combining marks, variation selectors, emoji modifiers, joined emoji, and regional-indicator pairs together; word splitting separates whitespace-delimited words while preserving whitespace statically. Random order uses OpenFilm's deterministic count-seeded shuffle, so repeated previews and exports match. A layer is limited to 2048 units, a 60-second maximum stagger, and a 60-second maximum per-unit duration. Call `animation.clear_text_split` to remove it. Text split animation and text-value keyframes cannot be active on the same layer. Preview and export sample the same interval schedule. Static iframe pages support a limited DOM-selector subset; complex selectors and dynamic page behavior remain migration gaps.

Example `animation` payload:

```json
{
  "split": "character",
  "preset": "typewriter",
  "duration_us": 0,
  "start_us": 250000,
  "stagger_us": 40000,
  "order": "forward",
  "direction": "in"
}
```

### OpenFilm CSS keyframe import

`project.import_openfilm` also reads a clip-level `overrides` entry without `at` and converts its `fade: [in, out]` seconds to picture-opacity and audio envelopes; times are rounded to milliseconds and applied to visual clips plus an audio clip or a video's embedded audio. `clip.set_playback_rate` preserves the fade lengths while anchoring fade-out to the new clip end; exact splits and source trims preserve envelope offsets. `clip.set_visual_fades` and `clip.set_audio_fades` edit those envelopes independently. The shared preview/export graph evaluates picture opacity on the original clip timeline. Local iframe pages with `#t=in,out` or a literal `window.film.duration` become native compositions for absolute/fixed pixel positioned text, solid backgrounds, and local images. Literal `window.film.width`/`height` and meta viewport dimensions set the page canvas. Static layer styles include opacity, rotation, object-fit, rectangular `clip-path: inset()` cropping, uniform `border-radius` and single-value `border-radius` keyframes, the 17 supported blend modes, `--fx-ax`/`--fx-ay` anchors, and text color/family/size. A uniform border radius can use px, vw, vh, vmin, or vmax; percentage radii are imported for square boxes, while elliptical percentages, slash syntax, and per-corner radii are diagnosed. Single-value `@keyframes border-radius` becomes the native `mask_radius_percent` track: pixel and viewport lengths are normalized against the target box short side, percentage radii require a square target, omitted endpoints inherit the static radius, and the shared easing/sample path drives preview and export. Imported corners use QiCut's editable rectangular mask, so preview, export, the native mask inspector, and `layer.set_mask` share the same result. Video/image media clips also import static uniform CSS `border-radius` and supported single-value radius keyframes into the native rectangular mask-radius property. Simple tag, `#id`, and `.class` selectors support `style`, `text`, `t`/`s`/`r`, and native text split presets. Complex selectors, nested containing blocks, external stylesheets, unsupported CSS, and dynamic page content receive itemized migration diagnostics; fade values whose sum exceeds the clip's timeline duration are diagnosed and skipped. Raw overrides JSON is bounded at 1 MiB.

The importer converts finite visual animations with whole-number iteration counts from 1 through 256 and `normal`, `reverse`, `alternate`, or `alternate-reverse` direction into ordered native keyframes. Each animation is bounded to 16,384 expanded keyframes. It supports `linear`, `ease`, `ease-in`, `ease-out`, `ease-in-out`, bounded `cubic-bezier(x1,y1,x2,y2)`, `step-start`, `step-end`, and bounded `steps(n, jump-start|jump-end)`. It accepts zero delay or `calc(var(--clip-length) - time)` delay, and can convert multiple comma-separated animations when they target different native properties. Supported keyframe properties are stage-space `translate` (`px`, `vw`, `vh`, or zero), multiplicative `scale`, `rotate` in degrees, `opacity`, uniform `border-radius` (pixel/viewport lengths or square-box percentages), paired `--fx-ax`/`--fx-ay` anchor offsets, and `--fx-brightness`, `--fx-contrast`, `--fx-saturate`, `--fx-hue`, `--fx-grayscale`, `--fx-invert`, `--fx-blur`, and `--fx-glow` (both 0..64 px). A filter custom property is animated only when the matching `filter()` function references `var(--fx-name)` in the clip's CSS filter declaration. Static CSS filter import supports `blur`, colored and offset `drop-shadow` (signed offsets up to 4096 px, blur 0..64 px, 3/4/6/8-digit hex, rgb/rgba, and black/white/red/green/blue/transparent), OpenFilm centered white `drop-shadow` glow, `brightness`, `contrast`, `saturate`, `hue-rotate`, `grayscale`, and `invert`. Animated blur and glow sample their easing curves at the render frame rate using FFmpeg runtime commands, with a combined one-million-command budget across each clip or composition render graph, including motion-blur branches. OpenFilm clip placement (`left`/`top`) and box dimensions (`width`/`height`) are static CSS geometry; attempts to animate them are diagnosed because OpenFilm animations transform the existing box. Missing 0% or 100% values inherit the static clip baseline. A delayed animation must use fill mode `both`; an animation ending before the clip must use `forwards` or `both`. Conflicting animations on the same native property, infinite or fractional iteration counts, expansion above 16,384 keyframes, backwards fill, `jump-none`/`jump-both` step positions, and unsupported properties/settings return migration diagnostics. Preview and export evaluate imported curves through the same render graph.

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

`clip.set_color_wheels` replaces `visual.color_wheels` for a video or overlay clip. Each of `shadows`, `midtones`, and `highlights` contains `red`, `green`, `blue`, and `master` gains, with 1.0 neutral. The accepted range is 0.2..1.8 for shadows/highlights and 0.1..1.9 for midtones. The native Color Wheels inspector exposes the three zones and channel/master adjustments. Rendering ports OpenFilm's log-style GradingTone curves into a 4096-entry 1D LUT after sRGB-to-ACEScct conversion, then returns through ACEScct-to-sRGB. This SDR path does not provide the full OCIO-managed OpenFilm color pipeline.

```json
{
  "shadows": { "red": 1.08, "green": 1.0, "blue": 0.92, "master": 1.0 },
  "midtones": { "red": 1.0, "green": 1.0, "blue": 1.0, "master": 1.0 },
  "highlights": { "red": 1.0, "green": 1.0, "blue": 1.0, "master": 1.0 }
}
```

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

Temperature, tint, contrast, highlights, shadows, and saturation accept `-100..100`; exposure accepts `-4..4` stops. Zero is neutral. The edit uses the shared revision/operation transaction and is undoable. QiCut's frame preview and export apply the same SDR FFmpeg approximation; this does not yet reproduce OpenFilm's ACEScct/OCIO colorimetry or shared grade layers. The separate 3D `.cube` LUT workflow is documented below.

### Rendered color scopes

`color.scopes.inspect` requires `project_id`, `expected_revision`, `sequence_id`, and `time_us`; optional `clip_id` selects isolated visual-clip analysis, and optional `max_edge` defaults to 1024 (range 256..=2048). It renders the requested frame through QiCut's shared graded sequence graph into a temporary PNG, analyzes it, and removes the temporary file; the project and export directory are not changed. The structured result includes `scope_schema_version`, four 256-bin histograms, luma and per-channel RGB parade density maps at 256×128, a BT.709 Cb/Cr vectorscope at 128×128 with RGB/CMY target points and a radial skin-line guide, and measurements for mean/median/2nd/98th-percentile IRE, clipping/crushing, estimated white balance in Kelvin/tint, saturation, and skin-line offset. Density arrays are row-major; waveform/parade row 0 is 100 IRE, vectorscope row 0 is positive Cr, x increases with Cb, and neutral is at the center. Fully transparent pixels are omitted. If `max_edge` is below one tenth of the sequence's longest edge, QiCut first renders at its supported 0.1 scale and applies a final bounded downscale to honor the requested edge. When `clip_id` is set, `time_us` must fall inside that clip's `[start_us, start_us + duration)` interval. QiCut evaluates the clip at its original sequence time, retains its own transforms/effects/animation, and removes other tracks and captions from a private project clone; a disabled clip and its track are temporarily enabled for this read-only analysis. The result includes `clip_id` when isolation is requested. Without `clip_id`, the tool analyzes the final sequence composite, including overlays and captions. The native Color Scopes inspector updates asynchronously while playback is paused and can switch between selected-clip and sequence-composite analysis, with histogram, waveform, RGB parade, and vectorscope views. Full OCIO input/output color management is not available.

Every project mutation requires project_id, expected_revision, and operation_id. Time fields use integer microseconds. A successful mutation returns the old/new revision and changed IDs. A stale revision or invalid project returns a structured error. The most recent 10,000 operation receipts persist in `QiCut-History.json` and deduplicate retries across restarts. After a receipt expires, its original expected revision is stale, so the operation cannot be applied twice. The native desktop and MCP server may open the same project together. `QiCut-Project.lock` serializes snapshot refresh/recovery and each durable transaction; snapshots refresh from disk, and a stale client receives `REVISION_CONFLICT`. Render tools also require an expected project revision; they do not mutate the manifest, and their output path/overwrite behavior is explicit.

`desktop.selection_context` reads the active native workspace, selected sequence, playhead, playback-only solo track IDs, the marked timeline range, clip/caption/review/media/Canvas selection, project revision, and a freshness indicator. The desktop writes the project-local `QiCut-DesktopContext.json` atomically and refreshes its heartbeat every second. Context older than three seconds is reported as stale; it is read-only and does not change the project revision. The same snapshot is available through `qicut://projects/{project_id}/desktop-context`.

`desktop.playback_control` sends `play`, `pause`, `seek`, `solo_tracks`, `set_range`, `clear_range`, or `play_range` to the active native desktop. `seek` requires `time_us` in integer microseconds and may name the selected `sequence_id`; seek positions beyond the active sequence duration are rejected. If a marked range exists, `play` starts that range; otherwise it starts from the current playhead. `solo_tracks` replaces the complete playback-only solo set with up to 96 audio-capable track IDs; an empty list clears solo. `set_range` requires `start_us` and exclusive `end_us`, both within the selected sequence; the desktop snaps them to the nearest rational frame boundary and enforces a minimum one-frame range. `clear_range` removes that temporary range. `play_range` explicitly starts at its beginning and stops at its exclusive end, including the bounded audio stream. To export the desktop-marked range, read `playback.marked_range` and `project_revision` from fresh `desktop.selection_context`, then pass its `start_us`/`end_us` as `from_us`/`to_us` to `render.start`. Marked ranges and solo state exist only in the desktop session and do not alter project content, revision, or exports until an explicit render job is requested. The tool requires a fresh desktop heartbeat, verifies the current project and sequence before acting, and returns playing state, solo IDs, marked range, and the resulting playhead. The desktop publishes a per-session token and ephemeral loopback address in its project-local context; the endpoint binds only to `127.0.0.1` and limits messages to 16 KiB.

The server can open a parseable manifest that fails semantic validation so `project.inspect` and `project.validate` can report its state. Mutations validate the entire candidate project before saving; use the diagnostics to repair invalid manifests before editing. On open, an unversioned QiCut manifest (schema 0) is upgraded to the current project schema under the project lock. The original manifest and any migrated legacy undo snapshots are preserved as uniquely named `QiCut-MigrationBackup-*.json` files; `project.inspect` and `qicut inspect` return the `QiCut-Migration-Report.json` contents. Unknown project formats and future schema versions are rejected without modification. Up to 100 undo/redo snapshots persist in `QiCut-History.json`. Each commit first writes `QiCut-Transaction.json`; startup completes an interrupted commit only if the manifest matches the recorded base or candidate project. Corrupt or revision-mismatched history fails closed with a structured error rather than silently discarding undo state. A new edit after undo clears the redo branch. Software that ignores QiCut-Project.lock may still race a commit; already-present external manifest changes are rejected.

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

Create a captions track with `track.create`, then import it with `caption.import_vtt`. Import replaces the track's existing cues and WebVTT metadata and derives stable, project-safe cue IDs from the track ID and cue order. It preserves the WebVTT header, NOTE/STYLE/REGION blocks, cue source IDs, cue placement settings, and optional OpenFilm `srclang`/`label` track metadata. Pass `language` and `label` when importing text extracted from an OpenFilm track element.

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

Use `caption.set` to add or replace a cue directly. Its `cue` object has `id`, `start_us`, `end_us`, `text`, and optional WebVTT `settings`, for example `line:85% position:50% size:80% align:center`; cue IDs follow the same 1–128 character project-wide ID rules as other objects. Settings are bounded and validated before they enter the project. `caption.set_visual_style` replaces QiCut's generated `::cue` visual override using optional `font_family`, `font_size_px` (6–400), `text_color`, `background_color`, `font_weight` (100–900 in steps of 100), `italic`, `underline`, `strike`, `outline_width_px` (0–16), and `outline_color` fields. Omitted/null fields clear that property; colors support the native renderer's CSS names and hexadecimal forms. The edit preserves authored STYLE blocks, is revision-checked and undoable, and rejects locked or non-caption tracks. The Win32 panel exposes the same fields; enter booleans as `true` or `false`. Use `caption.set_styles` when an agent needs to author selectors or CSS declarations directly; it atomically replaces all STYLE block contents, up to 256 blocks, 64 KiB each, and 1 MiB total. `caption.word_timing` takes an ordered `words` array of exact text tokens and absolute sequence `start_us` values, matches each token against cue text from left to right (including Chinese and other unspaced scripts), and writes standard inline WebVTT timestamps at 1 ms precision. It strips previous inline timestamps before applying new ones; an empty list clears them. Other inline markup must be removed first. Preview/export renders supported `:past`/`:future` CSS states at timestamp boundaries. `caption.delete` removes one cue. `caption.export_vtt` returns normalized WebVTT text plus optional language/label fields, and `timeline.inspect` returns native cue and track metadata. Import/export preserves file-level metadata, cue source IDs, and cue placement settings. Re-export uses millisecond precision. Preview/export converts each enabled caption track to an independent ASS stream for FFmpeg/libass. Static `::cue` selectors for cue IDs, tags, classes, voices, and language, common font/color/decoration/opacity/shadow declarations, cue line/position/alignment, and basic REGION anchors/clipping are mapped into ASS. Inline WebVTT timestamp tags also drive `:past`/`:future` pseudo-state styling, rendered as ASS event segments at timestamp boundaries. Arbitrary `@keyframes`/CSS animation curves, some WebVTT layout details, and CSS properties without an ASS equivalent are not rendered equivalently.

`caption.translate` sends the complete source cue list to a user-configured OpenAI-compatible Chat Completions endpoint (`/v1/chat/completions` by default; an alternate path may be selected under the same saved service). The request contains only cue IDs and text plus the requested languages and optional terminology instructions; it does not upload media. QiCut requires exactly one translation for every cue, rejects duplicate/missing IDs and any changed inline WebVTT tags or timestamp tokens, and creates a new captions track in one revision-checked undoable command. The original track remains unchanged; cue times, WebVTT source IDs, placement settings, and track header/NOTE/REGION/STYLE metadata are copied. The new track receives new QiCut cue IDs and the target language. A request is sent once with no automatic retry. The whole-track limit is 1000 cues, 1 MiB source text, and a 4 MiB response.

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

`canvas.generate_image` executes one image brief through a user-configured OpenAI-compatible image service. `service_id` and `model` may be provided in the call or stored on the generation node. Incoming edges from registered image assets and completed image-generation nodes become image references; incoming note edges add prompt context. The node's aspect ratio, size, quality, transparency, mask and GIF settings are mapped to `image.generate`; unsupported video/audio-only options and SVG output return explicit errors. A successful image is imported with its prompt, service, model and options provenance, then linked as the node's active output in a revision-checked, undoable Canvas edit. `canvas.to_timeline` can then place it through a connected cut node.

Supply a unique `operation_id` for one intended generation. QiCut derives a stable asset ID from the project, board, node and operation ID. Repeating the same request returns its existing linked output or completes the Canvas link when the asset import succeeded before a process interruption; it does not issue another provider request in those cases. The project revision is checked before a new provider call. If the brief changes while the provider is running, QiCut keeps the imported asset and returns `CANVAS_CHANGED_DURING_GENERATION` instead of attaching it to a different brief. Each call creates one output; a new `operation_id` creates another version on the same node. Nodes retain at most 50 outputs. Provider calls are sent once with no automatic retry, and their fees are controlled by the configured provider.

```json
{
  "project_id": "qicut-demo",
  "expected_revision": 8,
  "operation_id": "canvas-image-opening-01",
  "board_id": "canvas_main",
  "node_id": "opening-image",
  "service_id": "image-provider",
  "model": "image-model"
}
```

The Win32 Canvas workspace supports board management, note/media/cut cards, drag and multi-selection, group/ungroup with member-aware group dragging, node connections, note editing, image-generation prompt/title editing, bounded cached image/video thumbnails, and sending a cut node to the active sequence. The native UI authors briefs; provider execution is currently exposed through MCP. Image generation is implemented; video, audio, speech and music generation, native provider controls, templates and board history remain future work. Board data can also be read through `qicut://projects/{project_id}/canvases/{board_id}`.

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

`preview.render_frame` returns PNG image content to the caller. `render.export` performs a bounded synchronous FFmpeg render; `render.start` starts an asynchronous export, `render.get` reports FFmpeg's live timestamp-based percentage and terminal result/error, `render.list` discovers retained jobs, `render.resume` retries a recoverable job, and `render.cancel` aborts an active job. Jobs pin the project revision and complete QiCut project snapshot at start. QiCut-Render-Jobs.json stores progress and up to 100 records; only one MCP render manager may hold the project job lock, the async FIFO queue is durable, and asynchronous jobs plus synchronous render.export share a two-slot render capacity. After restart, queued/rendering jobs become interrupted; render.list discovers them and render.resume reruns from the pinned project snapshot with saved settings. Resume starts FFmpeg from the beginning rather than a frame checkpoint. Successful jobs release their duplicate project snapshot; failed, cancelled, and interrupted jobs keep it for retry. Completed MP4 or MOV files are moved into place only after a successful render, while cancellation discards the temporary output. The default is H.264/AAC MP4; pass `alpha: true` with an `.mov` output name for lossless QTRLE/ARGB over a transparent sequence background. Set `four_k: true` for 3840-pixel-wide output or provide `scale` from 0.1 through 8; explicit `scale` overrides `four_k`. For a section render, supply both `from_us` and `to_us` as integer microseconds with `0 <= from_us < to_us <= sequence duration`; the exported interval is `[from_us, to_us)`, audio and video are trimmed and reset to zero together, and the result reports the original `start_us` plus rendered `duration_us`. For temporal motion blur, set `motion_blur: true` (8 samples by default), or set `samples` from 1 through 64 and `shutter` from 0 through 1 frame (default 0.5); samples are centered around each output frame and accumulated through the shared render graph. `samples: 1` or `shutter: 0` disables temporal accumulation. Audio remains at the sequence sample rate, transparent output uses premultiplied alpha during accumulation, and results report `motion_blur_samples` and the configured `shutter`. Alpha scaling uses premultiplied color to reduce edge halos. Timeline preview and export share the same validated render plan. Clips and composition layers store OpenFilm CSS `mix-blend-mode`; MCP exposes `clip.set_blend_mode` and `layer.set_blend_mode`. The renderer supports all 17 modes in the shared graph: 13 separable modes use alpha-aware source-over compositing, and the four non-separable HSL modes use the CSS Lum/Sat/SetLum/SetSat compositor. The native Win32 Inspector Blend tab can select all 17 modes and applies edits through the same undoable project command as MCP. Video and image clips support static position, size, rotation, opacity, contain/cover/fill fitting, position/scale/rotation/opacity keyframes, and typed color/blur effects and imported 3D .cube LUTs; animated transforms preserve the original layer center and split animation clock. Audio clips are mixed into the sequence, support -1..1 stereo pan (left/center/right), and can apply timeline-time fade-in/fade-out curves after playback-rate conversion. Composition clips render native text, rectangle/ellipse/line, image/video, and nested composition layers with static transforms, position/scale/anchor/rotation/opacity and CSS filter keyframes, and text keyframe changes. Animated transforms reserve transparent canvases from keyed scale maxima and use a circumscribed bound for rotation so output dimensions remain stable; requests exceeding the 16,384-pixel layer bound fail before render. Nested compositions are rendered dependency-first to temporary alpha-preserving intermediates and cleaned up with the render plan. Cyclic nesting is rejected. Enabled caption tracks are converted to per-track ASS files and rendered through FFmpeg's libass `ass` filter; the configured FFmpeg build must include that filter. WebVTT cue `line`, `position`, `size`, `align`, `vertical`, and forward-compatible token settings remain stored/exportable, while static CSS selectors, common font/color/decorative properties and basic REGION placement/clipping are mapped to ASS. Inline WebVTT timestamps can switch `:past`/`:future` styling at timestamp boundaries. Arbitrary `@keyframes`/CSS animation curves and some WebVTT layout details are not rendered equivalently; MCP translation and basic typed caption-style controls are available. Effect values are bounded in project validation, and blur radius is additionally checked against fitted clip dimensions before rendering. Masks, keying, batch export, and AI effects are future work. See the [FFmpeg `ass` filter documentation](https://www.ffmpeg.org/ffmpeg-filters.html#ass-1) for the subtitle filter requirement.

`audio.loudness_analysis` renders the selected sequence mix (or a requested timeline interval) to 48 kHz float PCM and measures it with FFmpeg `ebur128=peak=true`; it returns integrated LUFS, LRA, and true peak without changing the project. Every video export applies the QiCut port of OpenFilm's default gain bus and 12-tap FIR true-peak lookahead limiter. Set `loudness_lufs` from -70 through -5 on `render.export` or `render.start` to add target gain, encode AAC, and remeasure the output. If the result misses the ±0.5 LU or -1 dBTP target, the encoder pass is corrected and retried up to three times. Results report the measured output and `within_target`; silence remains silent and reports that no integrated loudness target was met.

## Durable export presets

`render.preset.create` saves a preset with a stable ID (up to 64 lowercase letters, digits, `-`, or `_`), a display name (up to 80 characters), and the complete render options. Values are validated before the preset is written. `render.preset.list` returns the saved configurations; `render.preset.update` replaces one configuration; `render.preset.delete` removes it. Presets are project-scoped, limited to 100, and stored atomically in `QiCut-Render-Jobs.json` under the same project lock as render jobs. `render.start_preset` takes the preset's options exactly and adds a sequence, expected project revision, output filename, and overwrite policy. Once a job starts, it stores its resolved render options and pinned project snapshot, so later preset edits or deletion do not change that job. Batch scheduling is available through render.batch.start and supports up to 20 outputs per atomic submission.

## Batch renders and queue

`render.batch.start` accepts `project_id`, `expected_revision`, `sequence_id`, and 1–20 `items`. Each item contains a `preset_id`, `output_name`, and explicit `overwrite` flag, so one batch can produce multiple formats or delivery sizes. QiCut checks every preset, sequence range, output extension, path, existing file, and duplicate output path before recording anything. The batch's jobs are then committed in one journal update; if validation or durable registration fails, no partial batch is queued.

Batch jobs have a shared `batch_id` and separate durable render job IDs. The FIFO queue starts at most two exports per project at a time; every completed or cancelled job releases a slot for the next queued job. Regular `render.start` and `render.start_preset` calls use the same queue. At most 100 job records are retained per project. `render.batch.get` returns aggregate status/progress and each child's current state. `render.batch.cancel` stops all queued/running children while preserving completed results. Failed or interrupted children can be retried individually with `render.resume`; after MCP restart, queued and running children become interrupted and keep their pinned project snapshots.

## Offline local media catalog

`media.search_local` searches an absolute directory explicitly supplied by the caller. It makes no network requests, rejects UNC/network paths, skips symbolic links, and bounds traversal to depth 8 and 20,000 entries. The case-insensitive query is matched against the relative path; all whitespace-separated terms must match. `kind` is optional (`video`, `audio`, or `image`), and `limit` defaults to 25 with a maximum of 100. Results contain absolute `path`, `file_name`, `kind`, and `size_bytes`; `truncated` reports when a traversal boundary was reached. Pass a returned path as `source_path` to `media.import` to copy and register the selected file.

### User-configured HTTP services

Configure services with `qicut service add`, `qicut service update`, `qicut service list`, `qicut service remove`, and `qicut service remove-key`. Service endpoints and notes are stored in the current user's `%APPDATA%\QiCut\QiCut-Services.json`; service keys are encrypted with Windows DPAPI before storage. Pass a key through an environment variable name using `--key-env`; the CLI never accepts the literal key as an argument or prints it. `service.list` returns IDs, endpoints, notes, and a `has_key` flag, never credential values.

`service.call` requires an ID from that list. It accepts an HTTP method, a path/query, extra headers, and one of JSON, UTF-8 text, or multipart fields/files. Multipart requests can contain up to 64 text fields and 16 files, with a 48 MiB total upload limit. Each file is selected by a registered project `asset_id`; QiCut never uploads an arbitrary filesystem path. `{key}` in the path or a header is filled from the protected credential locally; otherwise QiCut applies the configured auth header. Keys are only sent to the configured origin. QiCut permits remote calls over HTTPS, permits HTTP only for loopback services, rejects dot segments, disables redirects, caps request and response bodies at 200 MiB, and times out after 600 seconds. It sends one request and does not automatically retry. Text/JSON is returned with a 20,000-character preview; image/audio/video responses are FFprobed, copied to managed media, and registered with the service ID as provenance. A caller may attach bounded structured generation metadata when importing a media response; QiCut stores it on the asset, and `expected_asset_kind` can reject mismatched media before import. `response_base64_json_pointer` can select a base64 raster image from JSON (for example `/data/0/b64_json`); QiCut decodes only recognized image formats under a 64 MiB limit and imports them through the same media path. Other binary response types are rejected.

### Remote MCP connectors

Add an endpoint with `qicut service add --name "My MCP" --url https://host.example/mcp --note "MCP Streamable HTTP endpoint"`; use `--key-env` for a secret. `mcp.connector.list` lists the fixed endpoints without connecting. The connector negotiates MCP Streamable HTTP sessions and provides paginated discovery for tools, prompts, resources, and resource templates, capped at 256 entries across 32 pages. `mcp.connector.call` and `mcp.connector.get_prompt` repeat discovery in a fresh session and validate the exact tool/prompt name before invocation. `mcp.connector.read_resource` reads a concrete URI returned by resource discovery; URI templates are listed for the agent to inspect and are not expanded by QiCut. The connector uses the endpoint and protected credential from QiCut settings; it does not accept a URL, header, subprocess, or local command from the AI request. Session IDs stay in memory for each request transaction and are never returned.

The client uses MCP Streamable HTTP JSON/SSE responses, HTTPS or loopback HTTP only, no redirects, no retries, an 8 MiB response limit and a 2 MiB argument limit. For SSE responses the native reader stops as soon as it has received the matching JSON-RPC response event, even when the server leaves the event stream open. QiCut runs the blocking Windows HTTP transport away from the MCP runtime thread. Remote tool descriptions, schemas, and results are untrusted content; listing tools has no remote tool effects, while `mcp.connector.call` may cause effects on the configured remote server. It does not support legacy SSE-only or stdio connectors, plugin command execution, or loading remote HTML/JavaScript workbenches.

`audio.transcribe` is a typed OpenAI-compatible transcription workflow over the same saved service credentials. It accepts one registered audio or video `asset_id`, extracts only its first audio stream with FFmpeg, and prepares a mono 16 kHz, 32 kbps MP3 in a private temporary directory. Preparation has a 600-second process limit; the normalized upload is capped at 25 MiB and is deleted after the request. The multipart request sends `file`, `model`, `response_format=verbose_json`, and word timestamp granularity, with optional `language` and `prompt`. It returns text, timed words/segments, and a WebVTT in the asset's source-relative timebase. If the service returns timed segments, WebVTT cues use those; otherwise a single cue spans the returned duration. The WebVTT can be passed to `caption.import_vtt` after the agent chooses a captions track and applies any needed timeline offset.

`audio.synthesize` sends an OpenAI-compatible `/v1/audio/speech` JSON request to a user-configured service (or a caller-selected path under the same fixed service base URL). It accepts text up to 4096 characters, model, voice, optional style instructions, speed from 0.25 to 4, and `mp3`, `opus`, `aac`, `flac`, or `wav` output. The response must have a supported audio media type; QiCut probes it, copies it into managed project media, registers the asset, and persists the exact text plus service ID, model, voice, format, speed, and instructions as structured generation provenance. The tool returns the registered asset and mutation so the agent can add the voice-over to a timeline.

`audio.voice_catalog` searches QiCut's bundled OpenFilm voice metadata snapshot (2,692 entries across ElevenLabs, Inworld, Cartesia, and Doubao). Filters include provider, provider model, exact BCP-47 language tag, gender marker, exact tag, featured status, and case-insensitive text search. Results are paginated with a default of 30 and a maximum of 100 voices, and include stable provider-specific voice IDs plus the models listed for that provider. This is a discovery snapshot, not a live account check; the returned ID works only when the configured synthesis service supports that provider/model/voice combination. Voice sample audio is not bundled.

`image.generate` sends OpenAI-compatible image generation JSON to `/v1/images/generations`, or multipart image edits to `/v1/images/edits` when the caller provides registered image references. It accepts the OpenFilm ratios `16:9`, `9:16`, `1:1`, `4:3`, `3:4`, `3:2`, `2:3`, and `21:9`; 1K, 2K, or 4K sizing; low/medium/high/xhigh/max quality; transparent background; PNG/JPEG/WebP/GIF output; GIF frame count 2–16 and frame duration 20–2000 ms; and up to 16 registered image files total across references plus one optional PNG mask or markup. The response may be a supported raster media response directly or include base64 image data at `/data/0/b64_json`; QiCut verifies the raster signature, applies a 64 MiB file and 16,384-pixel/100-megapixel dimension bound, probes the image, and imports it into managed project media with prompt/provider/model/options provenance. The returned asset can be placed on a timeline or composition. SVG output, image search, provider/model catalogs, live voice/account discovery, cost estimates/approval, music/SFX, cutout, video search/generation, and resumable provider jobs remain unimplemented. Each generation call is sent once without automatic retry.

QiCut also bundles 20 offline CC0 sound effects from the OpenFilm built-in sound library. `media.library_search` searches their English/Chinese names, tags, and categories; `media.library_take` copies the chosen `library_asset_id` into project media and saves its `qicut://library/...` source and CC0 license on the asset. The native Win32 toolbar's **CC0 SFX** menu offers the same catalog and asynchronously takes the selected sound into the project and places it on an editable audio track. All paths are local and make no network requests. Built-in music, voice, stickers, images, video, and third-party providers remain unavailable.

## Native clip and layer masks

`clip.set_mask` and `layer.set_mask` set the same typed static mask on a timeline clip or composition layer. The `mask` value may be `null` to clear it. Supported shapes are `linear`, `mirror`, `ellipse`, `rect`, `star`, and `heart`.

```json
{
  "shape": "rect",
  "x_percent": 50,
  "y_percent": 50,
  "width_percent": 75,
  "height_percent": 60,
  "rotation_deg": -12,
  "feather_percent": 1.5,
  "radius_percent": 5,
  "invert": false
}
```

Position is relative to the fitted box. Box shapes use width and height percentages; `mirror` uses `height_percent` as the band width and `linear` uses only the center/boundary position. Feather and radius percentages use the fitted box's shorter side. `ellipse` cannot rotate; `star` and `heart` have hard edges. Mask alpha is applied after clip effects and before crop/transform; rendering preserves RGB and multiplies source alpha in the shared preview/export FFmpeg graph. Static masks generated by OpenFilm are imported from supported gradient/SVG shapes. OpenFilm's generated edge fades are also imported and can be edited independently of the shape mask.

`clip.set_mask_fade` and `layer.set_mask_fade` accept `fade: null` to clear edge fades, or an object with at least one edge enabled. The size is a percentage of that edge's box axis.

```json
{
  "top": true,
  "right": true,
  "bottom": false,
  "left": true,
  "size_percent": 10
}
```

`clip.set_mask_stroke` and `layer.set_mask_stroke` accept `stroke: null` to clear the outline, or an object with `width_percent` (0..100000 percent of the fitted box's shorter side), `color` (`#RRGGBB` or `#RRGGBBAA` sRGB), and `position` (`inside`, `center`, or `outside`). A stroke requires a geometric mask.

```json
{
  "width_percent": 2,
  "color": "#FFAA33E6",
  "position": "outside"
}
```

Fade coverage multiplies shape-mask and stroke coverage and is rendered in the same preview/export graph. OpenFilm's generated mask-stroke SVG filters and auxiliary mask layers are recognized and converted into this typed stroke. Arbitrary custom CSS compositing remains unsupported.

## Mask keyframes

`clip.set_keyframes` and `animation.set_keyframes` also accept `mask_position`, `mask_size`, `mask_rotation_deg`, `mask_feather_percent`, and `mask_radius_percent`. Position and size use vector2 percentages; position is bounded to -500..600% and size to 0.5..1000%. Rotation is -180..180 degrees and unavailable for `ellipse`; feather and radius are 0..100%. Each object must already have a geometric mask. Radius animation is valid for `rect`; feather animation is valid for all shapes except `star` and `heart`. These tracks use the existing Linear, Hold, and Bezier easing model and are evaluated inside the shared preview/export render graph. Clip keyframe times use the clip's original local timeline in integer microseconds, including the persisted animation offset; composition layer times use composition-local microseconds. `animation.sample` can evaluate a composition layer property and `clip.animation.sample` can evaluate a clip property without changing the project. For the clip sampler, `time_us` is relative to the current clip segment and must not exceed its timeline duration; the result reports both this time and `animation_time_us`, the original clip-local sample time after applying the split offset.

The OpenFilm importer reads `/* mask-keys pos ...; size ...; rotate ...; feather ...; radius ... */` metadata embedded in generated `@keyframes` blocks. Per-key `linear`, `ease`, `ease-in`, `ease-out`, `ease-in-out`, and bounded `cubic-bezier(...)` easing are preserved. Unsupported or shape-incompatible mask metadata produces migration diagnostics.

## 3D `.cube`, `.ctf`, and `.clf` LUTs

`media.lut_import` accepts a local `.cube`, `.ctf`, or `.clf` file. Source files are limited to 64 MiB; validated managed LUTs are limited to 128 MiB. `.cube` input supports complete finite 3D tables with edge sizes 2–129 and optional `TITLE`, `DOMAIN_MIN`, and `DOMAIN_MAX`. A direct CTF/CLF `LUT3D` with explicit tetrahedral interpolation preserves its original edge size (2–129) while converting blue-fastest data to `.cube` red-fastest order. Ordered chains of `Matrix`, `Range`, `ASC_CDL`, `Exponent`/`Gamma`, `Log`, `ExposureContrast`, `GradingPrimary` (linear/log/video forward and reverse), forward `GradingTone` (linear/log/video), `GradingRGBCurve` (linear/log/video forward and reverse, optional explicit `Slopes` and `bypassLinToLog`), forward `GradingHueCurve` (linear/log/video, eight channels, optional `Slopes` and `hsyTransform="none"`), linear `LUT1D`, and `LUT3D` (up to 256 operations, with 8i/10i/12i/16i/16f/32f bit depths) are sampled into a 65³ tetrahedral cube; trilinear/default LUT3D operations use this sampled path. Exponent/Gamma supports basic forward/reverse, version-appropriate mirror/pass-through, and monCurve styles. Log supports `log2`/`log10`, inverse styles, Cineon parameter conversion, modern per-channel log parameters, and camera-log linear toes. ExposureContrast supports `linear`, `linearRev`, `video`, `videoRev`, `log`, and `logRev`, including its default gamma/pivot/log parameters. GradingTone supports forward linear/log/video styles; inverse GradingTone styles are rejected because OpenFilm does not execute them. GradingRGBCurve uses OpenFilm monotone RGB B-spline fitting and inverse evaluation, with the linear-style log-linear conversion unless `bypassLinToLog="true"`. GradingHueCurve supports forward linear/log/video styles, eight OpenColorIO hue channels, explicit slopes, and optional `hsyTransform="none"`; inverse styles are rejected because OpenFilm does not execute them. Chain baking is approximate, including nonlinear and 1D operations. Aggregate source chain tables are limited to 8 million values. Alpha-channel operations outside the RGB LUT model, LogParams alpha references, other operation types, and LUT1D `halfDomain`, `rawHalfs`, or `hueAdjust` encodings fail with an explicit diagnostic. The managed QiCutLut stores the normalized `.cube` path and reports the source extension in `lut.source_format`; older manifests omit this optional provenance field. CTF/CLF descriptions and IDs are not preserved in the converted cube. The returned `lut_id` is referenced from a clip's ordered effects, for example:

```json
{
  "kind": "lut3d",
  "lut_id": "warm_print"
}
```

CTF/CLF FixedFunction supports `GamutComp13Fwd/Rev`, `Rec2100SurroundFwd/Rev` (plus the legacy `Surround` alias), RGB/HSV, RGB/HSY, XYZ/xyY/uvY/Luv, and linear/PQ conversions. ACESOutputTransform20Fwd/Inv compile their nine parameters (whole-number peak luminance in nits plus limiting RGB and white xy chromaticities) into display-specific tone/chroma/gamut tables; ordered CTF/CLF chains sample this operation into a 65³ LUT, so baking is approximate. Preview and export use FFmpeg's tetrahedral `lut3d` interpolation with a temporary copy pinned to the render session. `lut.remove` rejects tables still used by a clip. The native Effects inspector also offers `.cube`/`.ctf`/`.clf` import, apply, and unused-entry removal. `.3dl`, full OCIO color management, and a full LUT preview/workbench remain unsupported; unsupported files fail with a diagnostic rather than being partially applied.

## Chroma key

`clip.set_effects` also accepts a `css_drop_shadow` effect. It preserves a CSS filter shadow's pixel offset, blur, sRGB color, and alpha. The renderer reserves transparent bounds for the larger absolute offset plus four sigma on every edge; any resulting layer edge above 16,384 pixels is rejected.

```json
{
  "kind": "css_drop_shadow",
  "offset_x_px": 8,
  "offset_y_px": 12,
  "sigma_px": 6,
  "color": "18243A",
  "alpha": 0.72
}
```

Offsets are limited to -4096..4096 px, sigma to 0..64 px, and alpha to 0..1. `color` contains exactly six hexadecimal RGB digits without a prefix. MCP can author these values directly; the native Effects inspector lists the shadow and adjusts its blur amount.

`clip.set_effects` accepts a `chroma_key` effect in the ordered stack. `color` is six hexadecimal RGB digits without `#` or `0x`; `similarity` is 0.00001..1 and `blend` is 0..1. The native Effects menu adds a green-screen preset, and its +/- controls adjust similarity. AI clients can set any supported key color and edge softness through MCP:

```json
{
  "kind": "chroma_key",
  "color": "00FF00",
  "similarity": 0.08,
  "blend": 0.12
}
```

The renderer applies the key in YUVA and converts back to RGBA for compositing; preview and export use the same graph. This is a static color key. Shape masks, layer masks, and AI subject cutout are separate capabilities and remain unavailable.

`clip.set_effects` also accepts the OpenFilm RGB curves as one ordered effect:

```json
{
  "kind": "rgb_curves",
  "master": [[0, 0], [0.5, 0.58], [1, 1]],
  "red": [[0, 0], [0.5, 0.5], [1, 1]],
  "green": [[0, 0], [0.5, 0.5], [1, 1]],
  "blue": [[0, 0], [0.5, 0.5], [1, 1]]
}
```

Each channel requires 2–32 finite `[x,y]` points in the 0..1 range, with x endpoints at 0 and 1, strictly increasing x with enough float32 precision to fit an interior knot, and nondecreasing y. QiCut fits OpenFilm's monotone RGB spline and samples master followed by red/green/blue into a 4096-entry FFmpeg 1D LUT. The native Effects inspector can select a channel and nudge its nearest interior midtone. The shared preview/export path currently applies these curves in QiCut's SDR domain; that is not colorimetrically equivalent to OpenFilm's ACEScct/OCIO working space. `color.scopes.inspect` returns frame-based numeric scopes to MCP clients, and the native Color Scopes inspector draws the same sequence-level analysis in four chart modes; a freeform curve editor and the complete OCIO-managed color pipeline remain to be implemented.

The same ordered `clip.set_effects` stack accepts OpenFilm's eight hue-curve channels:

```json
{
  "kind": "hue_curves",
  "curves": {
    "hue_hue": [[0, 0], [0.1666667, 0.1666667], [0.3333333, 0.3333333], [0.5, 0.58], [0.6666667, 0.6666667], [0.8333333, 0.8333333]],
    "hue_sat": [[0, 1], [0.1666667, 1], [0.3333333, 1], [0.5, 1], [0.6666667, 1], [0.8333333, 1]],
    "hue_lum": [[0, 1], [0.1666667, 1], [0.3333333, 1], [0.5, 1], [0.6666667, 1], [0.8333333, 1]],
    "lum_sat": [[0, 1], [0.5, 1], [1, 1]],
    "sat_sat": [[0, 0], [0.5, 0.5], [1, 1]],
    "lum_lum": [[0, 0], [0.5, 0.5], [1, 1]],
    "sat_lum": [[0, 1], [0.5, 1], [1, 1]],
    "hue_fx": [[0, 0], [0.1666667, 0], [0.3333333, 0], [0.5, 0], [0.6666667, 0], [0.8333333, 0]]
  }
}
```

Each channel has 2–32 strictly increasing x coordinates in 0..1; gain channels use y in 0..4, `hue_fx` uses -1..1, and `hue_hue`, `sat_sat`, and `lum_lum` are nondecreasing. The eight arrays can be sent together so the operation remains atomic. The total across all eight channels is limited to 56 points to keep OpenColorIO's fitted knot count bounded. OpenFilm's layer adjust API surfaces the first five channels; QiCut also preserves the other three channels from the full OpenColorIO operation. Preview and export fit the OpenFilm hue splines and log-style HSY math in ACEScct, then sample the result into a 33×33×33 FFmpeg 3D LUT. The native Effects inspector can select any of the eight channels and nudge its nearest interior point. The native Color Scopes inspector and numeric MCP scopes operate on the SDR final-sequence image pipeline; full OCIO input/output transforms and a freeform curve canvas remain unavailable.

## Read-only MCP resources

- `qicut://guides/system-prompt` — the bundled MCP-first QiCut collaboration instructions.
- `qicut://skills/index` — the list of built-in task guides.
- `qicut://skills/{name}` — built-in `editing`, `animation`, `review`, `color`, and `media-render` workflow guidance.
- `qicut://projects/{project_id}/summary`
- `qicut://projects/{project_id}/skills-index` — index of valid project-local Skills.
- `qicut://projects/{project_id}/skills/{name}` — one project-local `SKILL.md`.
- `qicut://projects/{project_id}/sequences/{sequence_id}/timeline`
- `qicut://projects/{project_id}/review`
- `qicut://projects/{project_id}/compositions/{composition_id}`
- `qicut://jobs/{job_id}` (resource template)

The server lists resources for the project configured when QiCut MCP starts. Project reads return the current revision and JSON snapshots; render-job resources are process-local and disappear after restart. Built-in skills are embedded and versioned with the binary. Project-local skills are discovered under `skills/<name>/SKILL.md`; links, path escapes, invalid names, and files larger than 512 KiB are ignored. Scanning is bounded to 256 directory entries, 64 valid skills, and 8 MiB; the index reports `truncated: true` when those limits omit entries. Only the Markdown file is exposed, never executed. Resources are read-only. All edits use revision-checked tools so the project store can validate changes and persist undo/redo and operation receipts.


