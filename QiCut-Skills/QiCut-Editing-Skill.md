# QiCut Editing Skill

## 检查

读取 `engine.capabilities`、`project.inspect`、`project.validate` 和目标 `timeline.inspect`。确认序列、轨道、片段 ID、媒体资产、时间范围、启用状态与 revision。若桌面选择上下文新鲜，优先把它作为用户当前焦点。

需要查看打开的桌面预览时，先读 `desktop.selection_context` 确认 `fresh: true`，再用 `desktop.playback_control` 的 `seek`、`play`、`pause` 控制当前序列；使用 `solo_tracks` 并提供完整的音轨 ID 集合可独听指定轨道，空集合清除独奏。要循环检查或审核一段内容，可调用 `set_range` 传入微秒单位的 `start_us` 和排他 `end_us`，再调用 `play_range`；时间会吸附到序列帧。`clear_range` 清除临时范围。导出桌面已标记的区间时，从新鲜上下文读取 `playback.marked_range` 与 `project_revision`，然后用它们填充 `render.start` 的 `from_us`/`to_us` 和 revision。桌面 `Export…` 菜单以及范围控制上的 `EXPORT` 可直接输出 MP4。独奏与范围只影响原生桌面状态和播放，不修改工程或导出参数；当前范围可从桌面上下文读取。

桌面剪辑可按 `I` 将当前播放头设为范围入点，按 `O` 设为出点；新端点与另一端之间保留合理的既有边界，并按帧对齐。先多选片段再按 `Shift+X`，可将范围设为所选片段在时间线上的最早起点至最晚终点。按 `Esc` 清除当前范围；若有曲线拖动、框选或范围拖动正在进行，第一次 `Esc` 只取消该手势。

## 修改

- 新片段使用 `clip.add`，显式给出序列、轨道、源范围、播放速率和时间线起点。
- 使用 `clip.move` 移动单个片段；对一个序列中的多片段设置不同的精确起点时，使用 `timeline.move_clips` 一次提交，避免逐条命令产生中间状态。`timeline.delete_clips` 可原子删除同一序列的多片段并保留空隙；`timeline.ripple_delete_clips` 删除后只在受影响的未锁定轨道闭合相应区间，不移动其他轨道，若区间与未选中片段相交则整体拒绝。桌面端的 `Shift+Delete` 对选中组使用同一可撤销命令。`timeline.duplicate_clips` 可按指定新 ID 与起点原子复制多片段并保留属性/动画。批量移动、删除、波纹删除和复制最多处理 999 个片段，要求目标轨道未锁定，并对最终工程状态整体校验。使用 `clip.trim`、`clip.trim_start`、`clip.split`、`clip.duplicate`、`clip.delete` 完成其他结构编辑。用 `clip.set_playback_rate` 将片段速度设为 0.1×–100× 的分数；它保留源区间和起点，更新片段长度并按新长度重定时关键帧与淡化包络。必要时重新读取时间线，确认切分、修剪、速度和吸附后的边界。
- 使用 `clip.set_state` 与 `track.set_state` 控制片段/轨道启用、静音和锁定；`clip.set_state` 也可调整音量与声像（-1 左、0 中、1 右）；不要把静音误认为禁用。
- 字幕 cue 用 `caption.set`/`caption.delete` 修改；翻译整轨时用 `caption.translate` 创建目标语言副本，原轨保持不变且翻译只通过校验后一次写入。常规字体、字号、文字颜色和背景色使用 `caption.set_visual_style` 的结构化 `style` 字段；它只替换 QiCut 的视觉覆盖并保留导入/手写 CSS 规则。高级选择器或其他 CSS 仍用 `caption.set_styles` 替换该轨完整 STYLE 块。对转写结果，可用 `caption.word_timing` 按顺序给 cue 中的 Unicode 文本片段写入绝对 `start_us`（毫秒精度）；空 `words` 列表清除时间标记。其他行内 markup 需要先从该 cue 移除。样式更新后调用 `preview.render_frame` 检查，CSS 属性按 QiCut 的 ASS 支持子集生效。
- 对批量调色复制使用 `clip.copy_color_adjust`；效果、视觉属性、淡化和关键帧使用各自专用工具。
- `clip.set_crop` 只更新矩形裁切，边距为相对 fitted clip box 的 top/right/bottom/left 百分比；要清除裁切时把四边设为 0。原生 Inspector 的 Crop 页支持逐边微调和重置。
- 合成图层可用 `layer.set_crop` 独立设置相同的矩形 inset；它不会覆盖位置、尺寸、旋转、透明度、object-fit 或混合模式，预览和导出共用图层裁切结果。
- 如需交接到 NLE，可按单轨调用 `nle.export_edl`，或用 `nle.export_fcpxml` 将一整个序列导出为带本地素材链接的可编辑 FCPXML 1.10。FCPXML 会把原生/嵌套合成渲染成带 alpha 的 QiCut MOV；必须保留响应里的所有 `composition_media` 文件。EDL 要求单轨直切、无重叠和 1× 速度；精确 30000/1001 与 60000/1001 使用 drop-frame，其它受支持帧率使用 non-drop。FCPXML 可保留多轨剪辑、常用变换、变速、音量/音频淡化和 Basic Title 字幕。检查输出诊断，核对动画、画面淡化、裁切/蒙版、调色、效果、声像和 WebVTT 样式是否有损。FCPXML 会链接工程内注册素材，导入 FCP 后仍需确认素材位置。导入 EDL 前选定启用、未锁定且不会与现有剪辑重叠的目标轨道；外部 reel 必须映射到已登记 asset ID。`nle.import_edl` 按 FCM/帧率检查 drop-frame 标签并以一次事务写入全部剪辑；FCPXML 导入现支持一个匹配帧率/画幅的序列和显式资源/轨道映射，调用 `nle.import_fcpxml` 后需检查损失诊断。
- OpenFilm 静态 `--fx-ax`/`--fx-ay` 与 MCP `clip.set_anchor`、`layer.set_anchor` 使用相对适配框中心的像素偏移；旋转/缩放后需回读预览确认锚点运动方向。
- 片段用 `clip.set_keyframes`、合成图层用 `animation.set_keyframes` 写锚点动画，属性值是 `vector2` 的 x/y 像素偏移，范围各为 ±65536；锚点和缩放/旋转使用相同的片段或合成局部时间。
- OpenFilm `@keyframes` 可转换有限次视觉动画：次数需为 1–256 的整数，支持 normal/reverse/alternate/alternate-reverse，展开后每个动画最多 16,384 个关键帧。支持 `translate`、`scale`、`rotate`、`opacity`、`--fx-ax`/`--fx-ay` 及 `--fx-brightness`/`--fx-contrast`/`--fx-saturate`/`--fx-hue`/`--fx-grayscale`/`--fx-invert`/`--fx-blur`/`--fx-glow`（相应变量需在 CSS `filter()` 中被引用），支持 linear/ease/有界 cubic-bezier、step-start/step-end 和有界 steps(n, jump-start|jump-end)、零延迟或 `calc(var(--clip-length) - 时间)` 延迟，也可组合目标属性不冲突的多条动画。OpenFilm 约定 `left`/`top` 与 `width`/`height` 是静态几何，不能作为动画属性；位置和尺寸动画应用 `translate`/`scale`。缺失的起止值以静态片段值补齐；延迟动画需 `both` 填充，提前结束需 `forwards` 或 `both`。静态 CSS filter 支持 blur、通用彩色/偏移 drop-shadow、OpenFilm 居中白色 glow、brightness、contrast、saturate、hue-rotate、grayscale、invert；动态 blur/glow 0..64 px 均按渲染帧率采样。检查导入诊断处理冲突属性、无限/小数次、超预算关键帧、jump-none/jump-both step 位置和其他不支持的 CSS。
- OpenFilm clip-level `overrides` 的 `[in, out]` 秒值会转为画面透明度和音频包络；`clip.set_playback_rate` 保留淡入/淡出长度并将淡出终点跟随新片段边界，精确切分和源区间修剪保留包络偏移。用 `clip.set_visual_fades` 与 `clip.set_audio_fades` 独立调整。静态 iframe 页面支持简单 tag、`#id`、`.class` selector 的 style/text/t/s/r 与受限文字拆分覆写；复杂 selector、动态页面和不支持 CSS 会返回迁移诊断。检查 `project.import_openfilm` 返回的逐项诊断，确认页面图层已经转换。
- 可在原生 Inspector 的 Blend 页或通过 `clip.set_blend_mode` / `layer.set_blend_mode` 设置 OpenFilm CSS 混合模式；渲染前查询 `engine.capabilities.render.supported_clip_blend_modes`。13 种逐通道模式和 4 种 HSL 非可分离模式均接入共享渲染图。
- 写入前确认最近 revision。每次成功后使用返回的新 revision；并发冲突时重新检查工程。

## Canvas 图片生成

- 用 `canvas.inspect` 读取 generation brief、入边、当前输出和项目 revision；先用 `service.list` 确认用户配置的图片服务 ID。
- 只对 `media_kind: image` 的 generation 节点调用 `canvas.generate_image`。调用可显式传 `service_id`/`model`，也可使用 brief 已保存的 provider/model；入边图片资产和已完成图片生成节点会作为引用，入边便签文本会拼入 prompt。
- 使用新的稳定 `operation_id` 执行一次预期生成。相同 operation ID 可回收已导入但未挂回节点的结果，不会重复请求已完成的 provider 调用；brief 在服务运行期间变化时，先检查返回资产再决定是否重新生成，不要把旧输出强行连到新 brief。
- 成功后回读 Canvas，确认 `active_asset_id` 和 revision，再将该 generation 节点接入 cut 节点并调用 `canvas.to_timeline`。视频、音频、配音和音乐 generation 节点目前不能通过此工具执行。

## 完成

回读时间线，确认目标时间段、轨道和源范围正确。用户要求成片时，使用 `render.start`、轮询 `render.get` 并报告最终输出路径与状态。

