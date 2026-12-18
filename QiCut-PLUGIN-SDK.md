# QiCut Native Plugin SDK

The QiCut plugin SDK is a data-only authoring contract for OpenFilm-shaped `openfilm.json` project plugins. It lets a plugin declare bounded native clip effects and animation actions, then apply them through the same QiCut project transaction used by the editor and MCP.

This SDK does not load plugin binaries, JavaScript, HTML workbenches, package scripts, or arbitrary processes. A plugin's `workbench` field can route to one of QiCut's built-in native workspaces (`canvas`, `screening`, `color`, or `edit`); it does not register a custom UI. Remote HTTP MCP services must match a user-configured QiCut service, and local stdio servers must refer to a server trusted by the current Windows user.

## Manifest contract

Each project plugin has a lowercase directory ID of 1–32 ASCII characters (`a-z`, `0-9`, and `-`) and an `openfilm.json` manifest no larger than 64 KiB. The manifest requires at least one localized `title`. Existing OpenFilm fields are preserved; QiCut validates the fields it consumes, including `requires` and the optional `native_workbench` extension.

The native workbench supports versions 1–3, 1–32 actions, up to 16 effects and 16 animation tracks per action, and up to 128 ordered keyframes per track. Version 1 accepts effect-only actions. Version 2 adds clip animation tracks. Version 3 adds complete typed QiCut effects and FaceRetouch/indexed drop-shadow animation channels. All effect values use the project model's validators; the target clip, duration, mask, LUT and other project constraints are checked again when the action is applied.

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

Effects in one action append in order. Animation tracks in that action replace only the named clip property tracks. Effects and animation changes are committed together as one revision-checked, undoable operation.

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

After installation, call `plugin.workbench_inspect` with `project_id` and `plugin_id` to discover enabled actions, their data, manifest digest, and schema. To apply an action, provide `plugin_id`, the exact discovered `action_id`, selected `clip_id`, current `expected_revision`, and a stable `operation_id` to `plugin.workbench_apply`. The operation writes one core transaction; conflicts reject without partially changing the project.

The desktop exposes enabled actions under **Plugin Clip Actions**. MCP agents and the native editor use the same parser, effect validator, command builder, revision checks, and undo history.

## Runtime boundary

The declarative SDK provides native clip effect and animation actions. Arbitrary custom workbench components, JavaScript/HTML execution, native plugin DLL loading, and general local plugin runtimes are not supported. For external capabilities, package a normal MCP server separately and bind it through a user-configured HTTP service or trusted local stdio server ID. QiCut does not treat a manifest as authority to launch commands or access credentials.
