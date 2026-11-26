# QiCut Editing Skill

## 检查

读取 `engine.capabilities`、`project.inspect`、`project.validate` 和目标 `timeline.inspect`。确认序列、轨道、片段 ID、媒体资产、时间范围、启用状态与 revision。若桌面选择上下文新鲜，优先把它作为用户当前焦点。

需要查看打开的桌面预览时，先读 `desktop.selection_context` 确认 `fresh: true`，再用 `desktop.playback_control` 的 `seek`、`play`、`pause` 控制当前序列；此操作只控制桌面播放状态，不修改工程 revision。

## 修改

- 新片段使用 `clip.add`，显式给出序列、轨道、源范围、播放速率和时间线起点。
- 使用 `clip.move`、`clip.trim`、`clip.trim_start`、`clip.split`、`clip.duplicate`、`clip.delete` 完成结构编辑。用 `clip.set_playback_rate` 将片段速度设为 0.1×–100× 的分数；它保留源区间和起点，更新片段长度并按新长度重定时关键帧与淡化包络。必要时重新读取时间线，确认切分、修剪、速度和吸附后的边界。
- 使用 `clip.set_state` 与 `track.set_state` 控制片段/轨道启用、静音和锁定；`clip.set_state` 也可调整音量与声像（-1 左、0 中、1 右）；不要把静音误认为禁用。
- 字幕 cue 用 `caption.set`/`caption.delete` 修改；用 `caption.set_styles` 只替换该轨 STYLE CSS，保持 cues 和 WebVTT 文件级元数据不变。样式更新后调用 `preview.render_frame` 检查，CSS 属性按 QiCut 的 ASS 支持子集生效。
- 对批量调色复制使用 `clip.copy_color_adjust`；效果、视觉属性、淡化和关键帧使用各自专用工具。
- `clip.set_crop` 只更新矩形裁切，边距为相对 fitted clip box 的 top/right/bottom/left 百分比；要清除裁切时把四边设为 0。原生 Inspector 的 Crop 页支持逐边微调和重置。
- 合成图层可用 `layer.set_crop` 独立设置相同的矩形 inset；它不会覆盖位置、尺寸、旋转、透明度、object-fit 或混合模式，预览和导出共用图层裁切结果。
- OpenFilm 静态 `--fx-ax`/`--fx-ay` 与 MCP `clip.set_anchor`、`layer.set_anchor` 使用相对适配框中心的像素偏移；旋转/缩放后需回读预览确认锚点运动方向。
- 片段用 `clip.set_keyframes`、合成图层用 `animation.set_keyframes` 写锚点动画，属性值是 `vector2` 的 x/y 像素偏移，范围各为 ±65536；锚点和缩放/旋转使用相同的片段或合成局部时间。
- OpenFilm `@keyframes` 可转换单次视觉动画：支持 `translate`、`scale`、`rotate`、`opacity`、`--fx-ax`/`--fx-ay` 及 `--fx-brightness`/`--fx-contrast`/`--fx-saturate`/`--fx-hue`/`--fx-grayscale`/`--fx-invert`/`--fx-blur`/`--fx-glow`（相应变量需在 CSS `filter()` 中被引用），支持 linear/ease/有界 cubic-bezier、零延迟或 `calc(var(--clip-length) - 时间)` 延迟，也可组合目标属性不冲突的多条动画。OpenFilm 约定 `left`/`top` 与 `width`/`height` 是静态几何，不能作为动画属性；位置和尺寸动画应用 `translate`/`scale`。缺失的起止值以静态片段值补齐；延迟动画需 `both` 填充，提前结束需 `forwards` 或 `both`。静态 CSS filter 支持 blur、OpenFilm 居中白色 drop-shadow glow、brightness、contrast、saturate、hue-rotate、grayscale、invert；动态 blur/glow 0..64 px 均按渲染帧率采样。检查导入诊断处理冲突属性、steps、重复/反向动画及其他不支持的 CSS。
- OpenFilm clip-level `overrides` 的 `[in, out]` 秒值会转为画面透明度和音频包络；`clip.set_playback_rate` 保留淡入/淡出长度并将淡出终点跟随新片段边界，精确切分和源区间修剪保留包络偏移。用 `clip.set_visual_fades` 与 `clip.set_audio_fades` 独立调整。静态 iframe 页面支持简单 tag、`#id`、`.class` selector 的 style/text/t/s/r 与受限文字拆分覆写；复杂 selector、动态页面和不支持 CSS 会返回迁移诊断。检查 `project.import_openfilm` 返回的逐项诊断，确认页面图层已经转换。
- 可在原生 Inspector 的 Blend 页或通过 `clip.set_blend_mode` / `layer.set_blend_mode` 设置 OpenFilm CSS 混合模式；渲染前查询 `engine.capabilities.render.supported_clip_blend_modes`。13 种逐通道模式和 4 种 HSL 非可分离模式均接入共享渲染图。
- 写入前确认最近 revision。每次成功后使用返回的新 revision；并发冲突时重新检查工程。

## 完成

回读时间线，确认目标时间段、轨道和源范围正确。用户要求成片时，使用 `render.start`、轮询 `render.get` 并报告最终输出路径与状态。
