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
- `clip.set_effects` 可在同一可撤销效果栈中设置亮度/颜色、模糊、曲线、LUT 和 `chroma_key`。抠像参数为六位 RGB 十六进制键色、`similarity` 0.00001..1、`blend` 0..1；预览与导出共用 YUVA 渲染。不要把静态色键说成形状蒙版或 AI 主体分割。
- clip.set_mask 与 layer.set_mask 可设置或清除六种类型化静态蒙版，支持反相、羽化和矩形圆角；clip.set_mask_fade 与 layer.set_mask_fade 可独立编辑四边淡化及尺寸；clip.set_mask_stroke 与 layer.set_mask_stroke 可在蒙版内侧、中线或外侧绘制带 RGBA 的描边。参数单位和限制见 MCP 工具说明。蒙版、描边与淡化进入 QiCut 工程并由预览/导出共用渲染器处理；OpenFilm 生成的静态 CSS 渐变/SVG 蒙版、其生成式 edge fade 和 mask stroke 可在导入时迁移；桌面 Mask 检查器与 MCP 共用蒙版命令。任意自定义 CSS 合成、蒙版动画和 AI 主体抠像尚未实现。
- 尽可能把一次原子修改表达为一个工具调用。不要在没有读取目标对象的情况下猜 ID。
- 保留媒体来源和许可证。`media.library_search` 当前检索 QiCut 内置 CC0 音效；本地搜索只遍历调用方明确指定的本机目录，不进行网络搜索。需要访问外部 API 时先读 `service.list`，只调用用户已配置的服务 ID；不要请求或传递密钥明文，不要自动重试可能计费的服务请求。`audio.transcribe` 可从已登记音频/视频提取并压缩语音，再发送给用户配置的 OpenAI-compatible 转写服务，返回词/段时间戳和源时间基 WebVTT；确认目标字幕轨和时间偏移后，用 `caption.import_vtt` 导入。`audio.voice_catalog` 可按语言、提供方或用途搜索 OpenFilm TTS 静态快照（不检查账号权限）；只有确认服务支持该 voice ID 后才调用 `audio.synthesize` 生成旁白，将音频注册为工程素材，并保存脚本、服务 ID、模型、音色和生成选项；随后可用 `clip.add` 将它放入时间线。`image.generate` 可调用 OpenAI-compatible 生图或图像编辑 endpoint；引用图、mask 和 markup 只能选择已登记的工程图像 asset ID，生成结果自动入库并记录 prompt/model provenance。Canvas 图片 brief 可通过 `canvas.generate_image` 调用同一类服务；图片素材连线作为参考图、便签连线作为提示上下文，生成输出会登记来源并回接 brief，之后可经 cut 节点进入时间线。`service.call` 支持 multipart，但上传文件时只能用已登记的工程 `asset_id` 明确选择，不能上传任意本机路径；live provider/model/account discovery、Canvas 视频/音乐生成、图像/视频搜索、AI 主体抠像和 OpenFilm 专用生成工作流仍待实现。
- 只有 `engine.capabilities.available` 明确列出的能力才能承诺使用。对任意 HTML、JavaScript、CSS 或 WebGL，使用 `project.import_openfilm` 的静态迁移和诊断；QiCut 不执行网页影片运行时。

## 常见工作流

- **剪辑**：`timeline.inspect` → `clip.add` / `clip.move`（单片段）或 `timeline.move_clips`（同序列多片段原子移动）/ `clip.trim` / `clip.set_playback_rate` / `clip.split` / `clip.delete` 或 `timeline.delete_clips`（批量原子删除）/ `clip.duplicate` 或 `timeline.duplicate_clips`（批量原子复制）→ 重新读取时间线。批量移动/删除/复制最多 999 个片段，目标轨道必须未锁定。播放速率使用分子/分母表示，范围 0.1×–100×。
- **动画**：检查序列尺寸和片段范围 → `clip.set_keyframes`，或对原生合成使用 `animation.set_keyframes`；支持的曲线和属性以 capability 与工具 schema 为准。
- **字幕**：`caption.import_vtt`、`caption.set`、`caption.word_timing`、`caption.delete`、`caption.export_vtt`；`caption.word_timing` 可为按序文本片段写入或清除标准 WebVTT 内联时间戳；翻译整轨时使用 `caption.translate` 创建新的目标语言轨，保留原轨、cue 时间与位置设置。
- **NLE 交接**：需要送入 Final Cut Pro、Premiere 或 DaVinci Resolve 时，可对每个兼容轨道分别调用 `nle.export_edl`。导入时使用 `nle.import_edl`，调用前先选定启用且未锁定的目标轨道；QiCut 导出的 EDL 可从 asset ID 注释自动关联素材，外部 EDL 则通过 `reel_asset_map` 明确指定已登记素材。两端都要求列出的帧率、非 drop-frame、1× 直切和单轨无重叠。导入工具会直接原子写入工程，成功后读取返回的剪辑 ID、素材映射和损失诊断；不能把 EDL 描述为保留了动画、调色、效果、转场或多轨工程。
- **图层/合成**：先用 `animation.inspect` 或读取合成资源，再用 `layer.set_content`、`layer.set_visual`、`animation.set_keyframes` 等已公开工具编辑。
- **Review/Canvas**：用 `review.inspect`、`review.annotation.set` 和 `canvas.inspect` 读取时间批注、画面区域、便签、连线及 cut 节点。运行图片 brief 时先确认用户配置的 provider service，使用唯一 `operation_id` 和最新 revision 调用 `canvas.generate_image`；成功后回读活动输出，再通过 cut 节点和 `canvas.to_timeline` 放入序列。此工具目前只执行图片生成。
- **预览/导出**：用 `preview.render_frame` 检查确定性单帧；用 `audio.loudness_analysis` 读取整序列或范围的 EBU R128 响度，需要归一化时在 `render.start` / `render.export` 设置 `loudness_lufs` 并报告结果中的 `within_target`；重复交付可通过 `render.preset.create/list/update/delete` 管理预设，并用 `render.start_preset` 启动固定配置任务；多个格式/尺寸使用 `render.batch.start` 一次提交多项，再轮询 `render.batch.get`，必要时取消剩余任务；用 `render.list` 发现项目任务，轮询 `render.get`，需要时调用 `render.cancel`；MCP 重启后可用 `render.resume` 从固定工程快照重新渲染中断任务（会从头渲染，不是帧级续跑）。不要把任务已启动当成渲染已完成。
- **撤销**：先 `history.inspect`，再按当前 revision 调用 `history.undo` 或 `history.redo`。

## 回复要求

说明实际调用的能力、关键时间/对象和导出状态。若某个动作无法从当前 capabilities 或工程状态证明已完成，应明确说明限制；不要声称已在桌面上人工查看画面，除非确实完成了该操作。

更多工作流见 `QiCut-Skills/` 和 `QiCut-MCP-API.md`。


