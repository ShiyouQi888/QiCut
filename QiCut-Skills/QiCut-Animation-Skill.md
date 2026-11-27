# QiCut Animation Skill

## 动画对象

片段可为位置、缩放、锚点、旋转、透明度及 CSS 亮度/对比度/饱和度/色相/灰度/反相/blur/glow 建立关键帧；原生合成图层可用 `animation.set_keyframes` 编辑相同的视觉属性，文字图层还可编辑文本关键帧。文字图层也可用 `animation.set_text_split` 设置 OpenFilm 的 `fade`、`rise`、`pop`、`blur`、`typewriter` 或 `drop` 拆分预设：按 `character`、`word` 或 `line` 切分，采用 `forward`、`reverse`、`center` 或确定性的数量播种 `random` 顺序，并选择 `in`/`out` 方向。开始时间、单位时长和间隔均为图层合成时间上的整数微秒；默认每单位间隔 40000 微秒（typewriter 为 60000），单图层最多 2048 个拆分单位、单单位动画和间隔上限均为 60 秒。需要清除时调用 `animation.clear_text_split`。拆分动画与文本值关键帧暂不能同时启用。Blur 和 glow 半径范围是 0..64 px，并以渲染帧率采样。先读取工程、序列尺寸、目标片段/图层及当前动画。

## 关键帧

- 时间以整数微秒传递，并遵循工具 schema 的局部时间语义；切分后先读取目标片段，再按其动画偏移编辑。
- 使用 `Linear`、`Hold` 或 `Bezier`。Bezier 控制点需在 `0..=1`；旧关键帧缺少控制点时按当前工程默认行为处理。
- 缩放是相对于序列尺寸的比例，不是输出像素。滤镜曲线使用标量：brightness/contrast 0..4、saturation 0..3、hue ±36000 度、grayscale/invert 0..1、blur/glow 0..64 px。避免在未检查画布边界的情况下放大或旋转到超出渲染尺寸限制。
- 锚点是相对适配框中心的 x/y 像素偏移，各轴范围为 ±65536；锚点必须与缩放或旋转变化一起预览，确认变换方向与画面边界。
- 一组属性变化尽量在同一关键帧工具调用中提交。读回关键帧并用 `preview.render_frame` 在关键时间点及中间时间点检查插值。

## 边界

`engine.capabilities.text_split_animation` 列出当前支持的六种拆分预设。静态 iframe 页面支持简单 DOM selector 覆写与受限原生文字拆分预设；复杂 selector、自动关键帧、任意 JavaScript 动画和 WebGL 场景仍未实现。执行前以 `engine.capabilities` 为准；预览和最终导出使用同一 QiCut 渲染计划。
