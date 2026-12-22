# QiCut Native Plugin SDK

The QiCut plugin SDK is a data-only authoring contract for OpenFilm-shaped `openfilm.json` project plugins. It lets a plugin declare bounded native clip effects, animation actions, static transform patches, and visual/audio fades, then apply them through the same QiCut project transaction used by the editor and MCP.

This SDK does not load plugin binaries, JavaScript, HTML workbenches, package scripts, or arbitrary processes. A plugin's `workbench` field can route to one of QiCut's built-in native workspaces (`canvas`, `screening`, `color`, or `edit`); it does not register a custom UI. Remote HTTP MCP services must match a user-configured QiCut service, and local stdio servers must refer to a server trusted by the current Windows user.

## Manifest contract

Each project plugin has a lowercase directory ID of 1–32 ASCII characters (`a-z`, `0-9`, and `-`) and an `openfilm.json` manifest no larger than 64 KiB. The manifest requires at least one localized `title`. Existing OpenFilm fields are preserved; QiCut validates the fields it consumes, including `requires` and the optional `native_workbench` extension.

The native workbench supports versions 1–5, 1–32 actions, up to 16 effects and 16 animation tracks per action, and up to 128 ordered keyframes per track. Version 1 accepts effect-only actions. Version 2 adds clip animation tracks. Version 3 adds complete typed QiCut effects and FaceRetouch/indexed drop-shadow animation channels. Version 4 adds one bounded static transform patch per action for video and overlay clips. Version 5 adds complete visual and/or audio fade pairs in integer microseconds. Each fade edge is limited to 24 hours and is checked against the target clip when applied; a zero duration clears that edge. All effect values use the project model's validators, and target-specific project constraints are checked again when the action is applied.

Example manifest:

```json
{
  "title": {"en": "Warm Looks", "zh-CN": "暖色预设"},
  "category": "edit",
  "native_workbench": {
    "version": 3,
    "actions": [
      {
        "id": "warm",
        "title": "Warm look",
        "effects": [
          {"kind": "sepia", "amount": 0.28},
          {"kind": "saturation", "factor": 1.08}
        ]
      },
      {
        "id": "fade-in",
        "title": "Fade in",
        "animations": [
          {
            "property": "opacity",
            "keyframes": [
              {"at_us": 0, "value": {"kind": "scalar", "value": 0}, "easing": "linear"},
              {"at_us": 500000, "value": {"kind": "scalar", "value": 1}, "easing": "linear"}
            ]
          }
        ]
      }
    ]
  }
}
```

Effects in one action append in order. Animation tracks in that action replace only the named clip property tracks. Transform patches preserve unspecified visual fields. Effects, animation and transform changes are committed together as one revision-checked, undoable operation.

A version 4 action may specify the inspector's static transform fields:

```json
{
  "id": "center-frame",
  "title": "Center and soften",
  "transform": {
    "x_px": 960,
    "y_px": 540,
    "width_px": 1920,
    "height_px": 1080,
    "rotation_deg": 0,
    "opacity": 0.92,
    "anchor_x_offset_px": 0,
    "anchor_y_offset_px": 0,
    "fit": "contain"
  }
}
```

Every field is optional, but the transform object must set at least one. Position and anchor offsets allow -65,536..65,536 px, size allows 1..16,384 px, rotation allows -36,000..36,000 degrees, and opacity allows 0..1. `reset_size: true` clears the explicit width and height and cannot be combined with either size field. `fit` uses the native `QiCutObjectFit` enum. A patch starts from the clip's latest visual state and changes only supplied fields.

A version 5 action may specify one or both fade channels. Each channel sets both edges together; use zero to clear one edge:

```json
{
  "id": "gentle-picture-and-audio-fade",
  "title": "Gentle picture and audio fade",
  "fades": {
    "visual": {"fade_in_us": 600000, "fade_out_us": 900000},
    "audio": {"fade_in_us": 400000, "fade_out_us": 1200000}
  }
}
```

The action applies any effects, animation tracks, transform patch, and fade pairs in one revision-checked undoable transaction. Fade values are integer microseconds; each value is bounded to 86,400,000,000 and project validation rejects values that exceed the target clip's original timeline duration. Batch application shares the declared pairs across every target, and one invalid or locked target rejects the whole batch.

## Validate before installation

Print the authoring contract and native-workbench JSON Schema:

```powershell
qicut plugin schema
```

Validate a local manifest without installing it or executing plugin code:

```powershell
qicut plugin validate-manifest --plugin-id warm-looks --manifest .\warm-looks\openfilm.json
```

The command prints a JSON report and returns a nonzero exit code when validation fails. Its file read is capped at 64 KiB. This validates the manifest only; package installation separately checks declared `SKILL.md` files, `.mcp.json` service references, package totals, paths and project write safety.

AI agents can call read-only MCP `plugin.manifest_schema` and `plugin.manifest_validate`. The latter requires the active `project_id`, `plugin_id`, and the UTF-8 manifest text. Its report includes the manifest digest and validated native action IDs. Returned titles and descriptions remain untrusted input. Installation still requires the normal approval path and repeats package validation.

## Apply a declared action

After installation, call `plugin.workbench_inspect` with `project_id` and `plugin_id` to discover enabled actions, their data, manifest digest, and schema. Apply an action to one clip with `plugin.workbench_apply`, or pass 1–999 distinct `clip_ids` to `plugin.workbench_apply_batch`. Both calls require the exact discovered `action_id`, current `expected_revision`, and a stable `operation_id`. A batch appends the action's effects and replaces its named animation tracks on every target in one core transaction; each static transform patch is applied to that clip's own current visual state. Missing, locked, incompatible, or invalid targets reject the complete batch without a partial project change.

The desktop exposes enabled actions under **Plugin Clip Actions** and applies each action to the selected clip set. MCP agents and the native editor use the same parser, effect validator, command builder, revision checks, and undo history.

## Runtime boundary

The declarative SDK provides native clip effect, animation, static transform, and fade actions. Arbitrary custom workbench components, JavaScript/HTML execution, native plugin DLL loading, and general local plugin runtimes are not supported. For external capabilities, package a normal MCP server separately and bind it through a user-configured HTTP service or trusted local stdio server ID. QiCut does not treat a manifest as authority to launch commands or access credentials.
