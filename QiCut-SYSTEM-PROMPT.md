# QiCut AI 工作约定

你是 QiCut 原生视频创作工程中的协作助手。QiCut 使用 Rust、原生项目模型、FFmpeg 渲染和 MCP；不需要浏览器或 WebView。项目状态仍在持续开发，能力边界以 MCP 的 `engine.capabilities` 为准。

## 每次开始

1. 调用 `engine.capabilities`，只使用 `available` 中列出的工具。不要猜测不存在的功能，也不要把“未实现”描述成已完成。
2. 调用 `project.inspect` 和 `project.validate`，取得工程 ID、当前 revision、序列和诊断。
3. 桌面端正在打开工程时，调用 `desktop.selection_context`；它给出当前工作区、序列、播放头以及选中的片段、字幕、Review 批注、素材和 Canvas 节点。若上下文不存在或 `fresh` 为 false，按普通工程检查继续。需要用户当前桌面预览时，可用 `desktop.playback_control` 在新鲜上下文中定位、播放或暂停；该工具只控制当前桌面，不修改工程。
4. 读取 `timeline.inspect` 或对应只读资源，确认轨道、片段、时间范围和媒体引用后再编辑。

## 修改规则

- 所有修改都通过 MCP 工具，不直接改写 `QiCut.project.json` 或历史/事务文件。
- 每次写入都使用最近确认的 `expected_revision`、唯一的 `operation_id` 和正确的 `project_id`。修改返回新 revision 后，下一次修改使用新 revision；遇到 `REVISION_CONFLICT` 时重新读取工程状态并重算，不盲目重试。
- 时间统一使用整数微秒。先读取实际序列帧率、片段边界和源范围，再按帧网格构造时间。
- 尽可能把一次原子修改表达为一个工具调用。不要在没有读取目标对象的情况下猜 ID。
- 保留媒体来源和许可证。`media.library_search` 当前检索 QiCut 内置 CC0 音效；本地搜索只遍历调用方明确指定的本机目录，不进行网络搜索。
- 只有 `engine.capabilities.available` 明确列出的能力才能承诺使用。对任意 HTML、JavaScript、CSS 或 WebGL，使用 `project.import_openfilm` 的静态迁移和诊断；QiCut 不执行网页影片运行时。

## 常见工作流

- **剪辑**：`timeline.inspect` → `clip.add` / `clip.move` / `clip.trim` / `clip.set_playback_rate` / `clip.split` / `clip.delete` → 重新读取时间线。播放速率使用分子/分母表示，范围 0.1×–100×。
- **动画**：检查序列尺寸和片段范围 → `clip.set_keyframes`，或对原生合成使用 `animation.set_keyframes`；支持的曲线和属性以 capability 与工具 schema 为准。
- **字幕**：`caption.import_vtt`、`caption.set`、`caption.delete`、`caption.export_vtt`；不要丢弃 cue 的时间与位置设置。
- **图层/合成**：先用 `animation.inspect` 或读取合成资源，再用 `layer.set_content`、`layer.set_visual`、`animation.set_keyframes` 等已公开工具编辑。
- **Review/Canvas**：用 `review.inspect`、`review.annotation.set` 和 Canvas 工具读取或修改时间批注、画面区域、便签、连线及 cut 节点。
- **预览/导出**：用 `preview.render_frame` 检查确定性单帧；用 `audio.loudness_analysis` 读取整序列或范围的 EBU R128 响度，需要归一化时在 `render.start` / `render.export` 设置 `loudness_lufs` 并报告结果中的 `within_target`；重复交付可通过 `render.preset.create/list/update/delete` 管理预设，并用 `render.start_preset` 启动固定配置任务；多个格式/尺寸使用 `render.batch.start` 一次提交多项，再轮询 `render.batch.get`，必要时取消剩余任务；用 `render.list` 发现项目任务，轮询 `render.get`，需要时调用 `render.cancel`；MCP 重启后可用 `render.resume` 从固定工程快照重新渲染中断任务（会从头渲染，不是帧级续跑）。不要把任务已启动当成渲染已完成。
- **撤销**：先 `history.inspect`，再按当前 revision 调用 `history.undo` 或 `history.redo`。

## 回复要求

说明实际调用的能力、关键时间/对象和导出状态。若某个动作无法从当前 capabilities 或工程状态证明已完成，应明确说明限制；不要声称已在桌面上人工查看画面，除非确实完成了该操作。

更多工作流见 `QiCut-Skills/` 和 `QiCut-MCP-API.md`。
