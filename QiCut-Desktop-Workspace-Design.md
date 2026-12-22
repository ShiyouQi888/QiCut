# QiCut Desktop Workspace Design

## Purpose

This document records the visual and interaction target for QiCut's native editing workspace. The user's supplied OpenFilm-inspired reference is a direction for the arrangement and visual hierarchy; it does not define QiCut behavior or replace the project's typed editing model.

The editor is a Rust desktop application using native Win32 windowing and drawing. The editing workspace must remain usable without a browser or an embedded web runtime.

## Reference composition

At a 1440 × 900 logical desktop size, keep the same proportions as the supplied 2880 × 1800 reference:

| Area | Target | Content |
| --- | ---: | --- |
| Application header | about 5% of height | QiCut identity, project menus, project/save state, collaboration, Share, Export |
| Media and tool library | about 28% of width | Media, Effects, Transitions, Titles, Audio tabs; search/import; two-column media cards |
| Program monitor | about 50% of width | Sequence name and format, composited output, timecode and playback controls |
| Inspector | about 22% of width | Video, Audio, Color and Speed tabs with controls for the selected item |
| Timeline | about 38% of height | Editing toolbar, time ruler, playhead, track headers, clips and audio waveforms |

Use narrow, consistent gutters between the panels. The timeline spans the full workspace width below the three upper panels. Preserve the reference's strong reading order: source material on the left, output in the center, editable properties on the right, and time based editing below.

## Visual language

- Use a near-black canvas, dark charcoal panel surfaces, subtle gray borders and bright text with muted secondary labels.
- Keep QiCut's periwinkle blue accent for selected tabs, primary playback, playhead emphasis and key actions. Use distinct clip colors to separate video, overlays, dialogue, ambience and music.
- Use compact sans-serif typography with legible timecodes and media names. Let section titles, labels and values create hierarchy without decorative effects.
- Use rounded panel and control corners consistently. Keep spacing and alignment steady across the media library, monitor, inspector and timeline.
- Use clear focus, hover, pressed, selected and disabled states. Icon-only actions need tooltips or accessible names and usable hit targets.
- Clip thumbnails and waveform previews represent the selected project's real media and edit state. Do not replace project data with fixed screenshot content.

## Behavior and resizing

- The library/monitor and monitor/inspector dividers are draggable. The timeline's upper divider is draggable. Preserve user-selected layout dimensions across launches.
- Resizing must keep the monitor and inspector functional; clamp the panel widths before the timeline or preview becomes unusable.
- The monitor displays the active sequence output and current sequence dimensions/frame rate. Playback, stepping, fit/full-size and fullscreen controls act on the same active sequence.
- The timeline shows track names and types, mute/visibility and lock state, clip placement, audio waveforms, time ruler and the current playhead. Selecting a clip updates the inspector.
- Import, search and media-card interactions use the project library. Media and editing actions must remain keyboard reachable and keep undoable project edits undoable.
- Keep preview, timeline and inspector state tied to the same active project and sequence. MCP operations update the same project model and must be reflected in the native view.

## Implementation references

- Native workspace drawing and panel composition: `apps/qicut-desktop/src/QiCutPaint.rs`.
- Workspace geometry, color values and shared layout bounds: `apps/qicut-desktop/src/QiCutWorkspaceLayout.rs`.
- Resizable panel preferences and native controls: `apps/qicut-desktop/src/QiCutWorkspaceSplitters.rs` and `apps/qicut-desktop/src/QiCutWindow.rs`.
- Timeline sizing and track layout: `apps/qicut-desktop/src/QiCutTimeline.rs`.
- Current native workspace capture: `target/QiCut-Workspace-User-Reference-Current-Release.png`.

## Review checklist

- At 1440 × 900, the upper three panels and full-width timeline retain the target proportions.
- The layout remains practical at smaller window sizes and after users move the dividers.
- Text, controls and timeline lanes remain readable at the active Windows display scale.
- The monitor, timeline and inspector all reflect the same project state.
- The workspace runs as the native QiCut desktop app with no browser requirement.
