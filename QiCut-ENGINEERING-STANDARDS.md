# QiCut Engineering Standards

## Identity and naming

- Rust packages use the lowercase qicut-* prefix. Public types use QiCut-prefixed names where a product-facing type name is appropriate; internal domain types stay descriptive.
- Authored Rust source files start with QiCut. Core project documents start with QiCut- or end with -QiCut.
- All 69 authored Rust source files currently use the `QiCut` filename prefix. Preserve this invariant for every new or renamed source file; do not add lowercase `qicut_*.rs` modules.
- Cargo.toml and .gitignore keep their conventional names because the Rust toolchain and Git discover those names directly. Their metadata/comments carry the QiCut marker and their package identifiers use qicut.
- The product marker is an explicit constant and format identifier, not an obfuscation mechanism.

## Architecture

- Keep project schema, editing operations, storage, MCP transport, rendering, and UI in separate modules with narrow public APIs.
- Editable compound clips use a `QiCutComposition.timeline_sequence_id` reference to an ordinary validated project sequence. Never flatten source clips into visual assets when that would lose source timing, playback rate, audio, effects, animation, or lane semantics; group/ungroup stays in QiCut core transactions, and the renderer traverses nested composition dependencies with cycle checks.
- MCP handlers translate validated inputs into domain commands. They never edit project JSON directly.
- All edits pass through revision checking, validation, a QiCut write-ahead transaction journal, and atomic manifest/history persistence. Startup must recover a pending journal or fail closed on a conflict.
- The renderer consumes immutable project snapshots. UI and MCP writes cannot mutate a snapshot currently being rendered.
- Do not add a framework or abstraction without a concrete consumer in the current milestone.

## Rust quality

- The workspace MSRV is Rust 1.89, including `std::fs::File`'s cross-process lock API.
- Use typed IDs, enums, and integer time values at module boundaries. Avoid untyped stringly-typed operation payloads.
- Represent frame rates and playback rates as reduced or validated rational values; never use floating-point time.
- Return structured errors with stable codes and user-facing messages. Do not use panic-based control flow in production code.
- Keep functions focused, state ownership explicit, and modules below a single product responsibility.
- Run formatting, linting, unit tests, integration tests, and cross-platform builds in CI before release.

## Project and MCP compatibility

- Project schema versions, domain API versions, and MCP protocol versions are independent.
- MCP tool names are stable public API. Their descriptions explain effects, constraints, time units, and whether they mutate state.
- Every mutation includes project_id, expected_revision, and operation_id. Conflicting writes fail explicitly.
- Tool results include structured status, changed IDs, new revision, warnings, and machine-readable error codes.
- MCP exposure is capability-based. Do not advertise rendering, import, or plugin operations until the implementation exists.
- Canvas geometry limits must match across project validation, MCP documentation, hit testing, viewport overview, and rendering. Native drag previews stay transient and commit as one revision-checked undoable operation.

## Security

- Scope an MCP process to a project selected by the user or host. Tool arguments never accept arbitrary project paths.
- Asset registration resolves existing project-relative files under the manifest directory and rejects traversal, absolute paths, and symlinks that resolve outside. Revalidate paths when opening them because files can change after registration.
- Never expose API keys, environment variables, arbitrary shell execution, or unrestricted filesystem access to tools.
- The app owns confirmation policy and audit records; MCP schemas do not grant authority by themselves.

- Canvas marquee selection is transient desktop view state and must not create project revisions. Hit testing and selection geometry use the same zoom/pan transform as Canvas painting; partial node overlap selects the node, and selecting a group removes its selected child nodes from the final selection.
