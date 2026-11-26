# QiCut Editing Skill

## 检查

读取 `engine.capabilities`、`project.inspect`、`project.validate` 和目标 `timeline.inspect`。确认序列、轨道、片段 ID、媒体资产、时间范围、启用状态与 revision。若桌面选择上下文新鲜，优先把它作为用户当前焦点。

## 修改

- 新片段使用 `clip.add`，显式给出序列、轨道、源范围、播放速率和时间线起点。
- 使用 `clip.move`、`clip.trim`、`clip.trim_start`、`clip.split`、`clip.duplicate`、`clip.delete` 完成结构编辑。必要时重新读取时间线，确认切分、修剪和吸附后的边界。
- 使用 `clip.set_state` 与 `track.set_state` 控制片段/轨道启用、静音和锁定；不要把静音误认为禁用。
- 对批量调色复制使用 `clip.copy_color_adjust`；效果、视觉属性、淡化和关键帧使用各自专用工具。
- `clip.set_crop` 只更新矩形裁切，边距为相对 fitted clip box 的 top/right/bottom/left 百分比；要清除裁切时把四边设为 0。原生 Inspector 的 Crop 页支持逐边微调和重置。
- 合成图层可用 `layer.set_crop` 独立设置相同的矩形 inset；它不会覆盖位置、尺寸、旋转、透明度、object-fit 或混合模式，预览和导出共用图层裁切结果。
- OpenFilm 静态 `--fx-ax`/`--fx-ay` 与 MCP `clip.set_anchor`、`layer.set_anchor` 使用相对适配框中心的像素偏移；旋转/缩放后需回读预览确认锚点运动方向。
- 片段用 `clip.set_keyframes`、合成图层用 `animation.set_keyframes` 写锚点动画，属性值是 `vector2` 的 x/y 像素偏移，范围各为 ±65536；锚点和缩放/旋转使用相同的片段或合成局部时间。
- OpenFilm `@keyframes` 可转换单次视觉动画：支持 `translate`、`scale`、`rotate`、`opacity`、`--fx-ax`/`--fx-ay` 及 `--fx-brightness`/`--fx-contrast`/`--fx-saturate`/`--fx-hue`/`--fx-grayscale`/`--fx-invert`/`--fx-blur`/`--fx-glow`（相应变量需在 CSS `filter()` 中被引用），支持 linear/ease/有界 cubic-bezier、零延迟或 `calc(var(--clip-length) - 时间)` 延迟，也可组合目标属性不冲突的多条动画。OpenFilm 约定 `left`/`top` 与 `width`/`height` 是静态几何，不能作为动画属性；位置和尺寸动画应用 `translate`/`scale`。缺失的起止值以静态片段值补齐；延迟动画需 `both` 填充，提前结束需 `forwards` 或 `both`。静态 CSS filter 支持 blur、OpenFilm 居中白色 drop-shadow glow、brightness、contrast、saturate、hue-rotate、grayscale、invert；动态 blur/glow 0..64 px 均按渲染帧率采样。检查导入诊断处理冲突属性、steps、重复/反向动画及其他不支持的 CSS。
- OpenFilm clip-level `overrides` 的 `[in, out]` 秒值会转为音频包络并保留在播放速率与切分时间轴中；selector DOM overrides 和画面 opacity fade 仍会返回迁移诊断。检查 `project.import_openfilm` 返回的逐项诊断，不能把局部音频淡化导入解释为完整页面覆盖迁移。
- 可在原生 Inspector 的 Blend 页或通过 `clip.set_blend_mode` / `layer.set_blend_mode` 设置 OpenFilm CSS 混合模式；渲染前查询 `engine.capabilities.render.supported_clip_blend_modes`。13 种逐通道模式和 4 种 HSL 非可分离模式均接入共享渲染图。
- 写入前确认最近 revision。每次成功后使用返回的新 revision；并发冲突时重新检查工程。

## 完成

回读时间线，确认目标时间段、轨道和源范围正确。用户要求成片时，使用 `render.start`、轮询 `render.get` 并报告最终输出路径与状态。
