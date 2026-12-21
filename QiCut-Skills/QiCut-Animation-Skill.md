# QiCut Animation Skill

## 动画对象

片段可为位置、缩放、锚点、2D 旋转、深度、3D X/Y 旋转、透明度及 CSS 亮度/对比度/饱和度/色相/灰度/反相/blur/glow 建立关键帧；原生合成图层可用 `layer.set_visual` 设置静态 `transform_3d`，并用 `animation.set_keyframes` 编辑相同的深度与 X/Y 旋转属性，文字图层还可编辑文本关键帧。OpenFilm 静态页面图层的 `--fx-z`/`--fx-rx`/`--fx-ry` 声明和关键帧也会迁移到这一模型。文字图层也可用 `animation.set_text_split` 设置 OpenFilm 的 `fade`、`rise`、`pop`、`blur`、`typewriter` 或 `drop` 拆分预设：按 `character`、`word` 或 `line` 切分，采用 `forward`、`reverse`、`center` 或确定性的数量播种 `random` 顺序，并选择 `in`/`out` 方向。开始时间、单位时长和间隔均为图层合成时间上的整数微秒；默认每单位间隔 40000 微秒（typewriter 为 60000），单图层最多 2048 个拆分单位、单单位动画和间隔上限均为 60 秒。需要清除时调用 `animation.clear_text_split`。拆分动画可与文本值关键帧同时启用；每个不同的文字值会在对应关键帧时刻重新开始拆分动画，相邻相同值会合并；每图层最多 512 个不同文字分段、所有分段合计最多 2048 个拆分单位。Blur 和 glow 半径范围是 0..64 px，并以渲染帧率采样。先读取工程、序列尺寸、目标片段/图层及当前动画。3D 剪辑属性使用 `clip.set_visual.transform_3d` 或片段关键帧 `depth_px`/`rotation_x_deg`/`rotation_y_deg`；合成图层使用 `layer.set_visual.visual.transform_3d` 与 composition-local `animation.set_keyframes`。预览与导出共用 OpenFilm stage-camera 模型，接近相机平面的值会得到有界渲染错误。

OpenFilm 的 11 个内嵌动态贴纸可通过 `media.library_search` / `media.library_browse` 发现，并用 `media.library_preview` 查看代表帧、`media.library_take` 生成透明 QTRLE/ARGB MOV 素材；素材取用后通过 `clip.add` 放到时间线，再用片段变换和关键帧调整位置、大小、旋转与不透明度。贴纸内部动画以源模板中的固定 3 秒周期渲染，不会作为独立 SVG 节点暴露给动画工具。

## 关键帧

- OpenFilm 锚点 X/Y 是两条独立动画通道；用 `anchor_x`、`anchor_y` 标量属性分别保留各自的时间和缓动。旧工程或需要同步两轴时仍可用 `anchor` vector2。两者同时存在时，轴向轨覆盖对应 vector 分量。先调用 `animation.property.catalog` 获取当前值形状与边界。

- OpenFilm 静态页面中的 SVG 描边 Trim 会迁移为 SVG 合成图层的 `stroke_trim_percent` 标量轨，范围 0–100。导入器保留正有限 `pathLength`，并把路径匹配到的 SVG CSS 描边样式写入原生 SVG；兼容的 `--fx-trim` 与 CSS `stroke-dashoffset` 关键帧都会映射到该轨。受支持的图层仅包含一个带正 `stroke-dasharray` 的绘图元素，关键帧 offset 必须保持在 `0..=dasharray`。该轨以合成图层本地时间逐输出帧采样，并进入共享预览/导出。可用 `animation.property.catalog` 查询该属性，再用常规 `animation.set_keyframes` / `animation.patch_keyframes` 编辑。OpenFilm 导出会将静态 SVG 和单条兼容 Trim 轨写成可编辑 inline SVG/CSS；其他 SVG 动画属性仍需有损拍平。

- Windows 桌面可从 `Transitions → Clip Motion - In/Out/Loop` 使用与 MCP 相同的 27 个 OpenFilm 片段动画预设。先选中单个 Video 或 Overlay 片段；重新应用会替换所选槽位并保留覆盖区间外的关键帧，`Clear … Motion` 会按原快照恢复该槽位。该操作进入同一可撤销工程事务。
- 时间以整数微秒传递，并遵循工具 schema 的局部时间语义；切分后先读取目标片段，再按其动画偏移编辑。
- 原生 Animation 检查器的 Auto Key 开关仅在当前桌面会话生效。开启时，静态属性 Apply 会按缓动选择框的值在播放头写入或替换关键帧；关闭时仅更新无关键帧属性的静态基线。MCP 动画调用仍显式提交关键帧。
- 使用 `Linear`、`Hold` 或 `Bezier`。Bezier 的 `x1/x2` 在 `0..=1`，`y1/y2` 在 `0..=2`，可表达 OpenFilm `in-pop` 的过冲曲线；透明度采样仍限制在 `0..=1`。旧关键帧缺少控制点时按当前工程默认行为处理。
- 缩放是相对于序列尺寸的比例，不是输出像素。滤镜曲线使用标量：brightness/contrast 0..4、saturation 0..3、hue ±36000 度、grayscale/invert 0..1、blur/glow 0..64 px。避免在未检查画布边界的情况下放大或旋转到超出渲染尺寸限制。
- 锚点是相对适配框中心的 x/y 像素偏移，各轴范围为 ±65536；锚点必须与缩放或旋转变化一起预览，确认变换方向与画面边界。
- 一个时间线片段需要同时改变多个属性时，优先用 `clip.set_keyframes_batch` 在单次事务提交 1–32 条不同属性轨道；只改单一属性时用 `clip.set_keyframes`。该操作会替换所列属性的完整关键帧列表，未列出的轨道保持不变。提交前确认目标片段、局部时间、属性值和缓动；提交后读回关键帧并用 `preview.render_frame` 在关键时间点及中间时间点检查插值。
- 要给一组镜头同步建立动画，使用 `timeline.set_keyframes_batch`：在同一序列中最多选择 999 个不同片段，每个片段提交 1–32 条属性轨道，全部共享一次 revision 检查、撤销记录和 operation ID。每个目标只替换列出的属性轨，其他动画保留；提交前读取目标片段、序列和 revision，提交后再检查关键帧并渲染代表帧。单个片段仍优先使用 `clip.set_keyframes_batch`。
- 要跨多个片段只改若干指定关键帧而保留同轨其它时刻，使用 `timeline.patch_keyframes`，每次最多 2048 个 `upsert`/`remove` 操作。`upsert` 只替换同一属性、同一时间点的值，或按时间插入新点；`remove` 必须命中精确已有时间。每个目标由 `clip_id + property + at_us` 唯一标识；不要在一笔编辑中重复目标。所有目标在一个 sequence、都位于未锁定轨道，并共享同一 revision、撤销事务与 operation ID。需要重写完整属性轨时才使用 `timeline.set_keyframes_batch`。
- 要在一笔事务内重写多个合成图层的完整属性轨，使用 `animation.set_keyframes_batch`：同一 composition 最多 999 个不同图层，每层 1–32 条唯一属性轨；未列出的轨道和属性保留。只想编辑多个图层上的具体时间点时使用 `animation.patch_keyframes`，最多 2048 条 upsert/remove，所有未提及时间点保留。要平移一组已存在的图层关键帧，使用 `animation.move_keyframes` 提交唯一 key 引用和共同的 signed `delta_us`；来源及目标时刻必须处于 composition 时长内，撞上未选关键帧时目标键会被替换。提交后用 `animation.inspect` 核对并在关键时刻调用 `preview.render_frame`。

## 字幕关键帧动画

## 自定义 CSS 蒙版动画

对片段使用 `clip.set_keyframes`，对合成图层使用 `animation.set_keyframes`，属性名为 `custom_mask_css`，值为 `{"kind":"custom_mask_css","value":<QiCutCustomMaskCss|null>}`。先读回目标对象和现有关键帧；重写完整属性轨前使用整轨接口，单点修改使用 `clip.keyframe.set` 或 `animation.keyframe.set`。每个蒙版最多 8 个 CSS mask-image 图层；列表中的 none 层提供零覆盖率，单独的 mask-image:none 表示不应用蒙版；当 image、repeat、composite、mode、origin 和 clip 保持一致时，兼容的 px/百分比 mask-size 可逐层插值；mask-size 与 mask-position 同时变化时，位置百分比、像素长度和边缘偏移会按动态 tile 尺寸连续计算；每个尺寸变化层须为 linear（包括动态对角 CSS 方向）、conic，或中心为百分比/边缘关键字的 radial 渐变；支持 ellipse/circle size keyword 和显式 px/百分比半径，circle percentage/side/corner 按变化中的 layer box 重算，px 半径保持固定像素值，并使用 repeat/no-repeat；radial 中心若使用 px/边缘偏移仍离散，具体渲染限制以 `engine.capabilities.mask_rendering.custom_css_layout` 为准。

同层的 linear/radial/conic 渐变只有在函数类型、repeating 模式和 stop 数量一致、其余 CSS mask 字段不变时，才会用 Linear/Bezier 同步插值几何与 stop 数据：linear 角度、radial 中心/半径、conic 中心/from 角度、stop 位置及 sRGB 预乘颜色通道。重复渐变的 stop 位置变化要求两端周期为正。Hold、函数类型/repeating 模式/stop 数量不匹配或其它 mask 布局改变会离散切换。播放头关键帧和区间中点都用 `preview.render_frame` 检查；不支持的 CSS 值会保留但可能产生渲染诊断。

## 字幕关键帧动画

用户要求动画字幕时，使用 `caption.set_styles` 更新目标字幕轨的 WebVTT `STYLE` 块；不要用 `caption.set_visual_style` 覆盖用户 CSS。渲染器支持匹配 `::cue` 规则的有界 `@keyframes` 子集，每 cue 最多 8 条动画；动画在同一渲染属性冲突时整组拒绝。可动画属性包括 `opacity`、`font-size`、`letter-spacing`、`color`、`background-color`、`text-shadow`、`filter: blur` 和受限 `transform`。动画可使用 `animation` shorthand 或顺序级联的 `animation-name`、`animation-duration`、`animation-delay`、`animation-timing-function`、`animation-fill-mode`、`animation-iteration-count`、`animation-direction` 与 `animation-play-state` 长属性。迭代次数为 0–100，精度 0.001；方向支持 `normal`、`reverse`、`alternate` 和 `alternate-reverse`。`infinite` 会在 cue 剩余时长内循环并受每 cue 512 点采样预算限制；`paused` 按 delay、direction 与 fill-mode 的时间零点状态冻结。每个关键帧的 `animation-timing-function` 控制后继区间。时间支持 `s`/`ms`，缓动支持 `linear`、`ease*`、有界 `cubic-bezier()`、`step-start`、`step-end` 和 `steps(1..64, jump-start|jump-end|jump-none|jump-both)`；省略 steps 位置时为 `jump-end`，`jump-none` 至少需要 2 步，跳变边界前 1 ms 和边界点均采样。`transform` 限于正向缩放、2D 旋转及零平移且可分解的 matrix；平移、斜切、反射和 transform-origin 尚不支持。受支持的 `::cue` 声明按 specificity/source order 应用普通规则和 `!important`；有效的 `!important` 会阻止同一属性的关键帧动画覆盖。复杂 `background` 简写动画、完整 CSS cascade/inheritance/layout 仍未支持。设置后使用 `preview.render_frame` 检查开始、步骤跳变、中间、迭代交界和结束位置。

## 边界

`engine.capabilities.text_split_animation` 列出当前支持的六种拆分预设。OpenFilm CSS 视觉动画导入接受 0–256 次有限迭代（含小数终轮，部分 Bezier 曲线会在精确终点切分），并将 infinite 动画展开到媒体片段结束（受 16384 个关键帧预算限制）；0 次迭代和 delay/结束填充均按 none/backwards/forwards/both 四种 CSS 语义处理。动画 shorthand 的零次数可写作 `0`，零延迟建议写作 `0s`。导入还支持 step-start/step-end 与 steps(n, jump-start|jump-end|jump-none|jump-both)，jump-none 至少需要两步；各步骤会展开为有界的原生关键帧。静态 iframe 页面样式与 Studio `at` 覆写支持 tag、`#id`、`.class`、属性存在/等值/词包含/连字符/前缀/后缀/子串（含 ASCII 不区分大小写 `i`）组合选择器，以及后代、子级、相邻兄弟和一般兄弟关系；支持结构伪类与 `:is()`/`:where()`/`:not()`/`:has()`，四类 nth 伪类均支持 `of <selector-list>`；选择器标识符和属性值支持有界 CSS 转义（原文最多 512 字节、16 个复合段、32 项列表、8 层嵌套）。交互伪类、伪元素、声明值内 CSS 转义、任意 JavaScript 动画和 WebGL 场景仍未实现。执行前以 `engine.capabilities` 为准；预览和最终导出使用同一 QiCut 渲染计划。

## Static vector composition layers

For reusable vector art or decorative overlays, add an SVG content layer (`kind: svg`) and store only static SVG markup. QiCut validates its bounded static element and attribute subset, rasterizes it with transparency in the shared preview/export path, and exposes all supported layer keyframes through the same animation tools as text, shapes, and media. Keep text as native text layers when it needs text keyframes. Do not emit scripts, CSS, embedded images, external links, text nodes, or SVG/SMIL animation; those features are not part of the static vector subset.
