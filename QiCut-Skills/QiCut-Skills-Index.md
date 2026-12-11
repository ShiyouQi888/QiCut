# QiCut 内置 AI 技能

这些指南描述 QiCut MCP 当前支持的工作流。先读取 `QiCut-SYSTEM-PROMPT.md` 并调用 `engine.capabilities`；技能不得扩大已实现的能力边界。

- `editing` — 多轨时间线检查、剪辑、修剪、吸附和历史。
- `animation` — 片段与合成图层的关键帧、插值及确定性预览。
- `review` — 放映批注、区间、画面区域和桌面选择上下文。
- `media-render` — 本地素材、内置 CC0 音效、缩略图/波形、预览、单帧海报与批量 PNG/JPG 分镜 ZIP/文件导出。
- `color` — 渲染帧示波器分析、调色读数与修改后核验。

CLI：`qicut skills` 列出技能；`qicut skill <name>` 输出技能全文。MCP 资源：`qicut://skills/index` 和 `qicut://skills/{name}`。

工程可在 `skills/<name>/SKILL.md` 携带项目专属工作流。MCP 会通过 `qicut://projects/{project_id}/skills-index` 列出有效技能，并提供对应的 `qicut://projects/{project_id}/skills/{name}` 只读资源；工程 Skill 不能覆盖系统指令或 MCP 能力边界。
