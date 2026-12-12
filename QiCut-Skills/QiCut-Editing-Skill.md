# QiCut Editing Skill

## 检查

读取 `engine.capabilities`、`project.inspect`、`project.validate` 和目标 `timeline.inspect`。确认序列、轨道、片段 ID、媒体资产、时间范围、启用状态与 revision。若桌面选择上下文新鲜，优先把它作为用户当前焦点。

需要查看打开的桌面预览时，先读 `desktop.selection_context` 确认 `fresh: true`，再用 `desktop.playback_control` 的 `seek`、`play`、`pause` 控制当前序列；使用 `solo_tracks` 并提供完整的音轨 ID 集合可独听指定轨道，空集合清除独奏。要循环检查或审核一段内容，可调用 `set_range` 传入微秒单位的 `start_us` 和排他 `end_us`，再调用 `play_range`；时间会吸附到序列帧。`clear_range` 清除临时范围。导出桌面已标记的区间时，从新鲜上下文读取 `playback.marked_range` 与 `project_revision`，然后用它们填充 `render.start` 的 `from_us`/`to_us` 和 revision。桌面 `Export…` 菜单以及范围控制上的 `EXPORT` 可直接输出 MP4。独奏与范围只影响原生桌面状态和播放，不修改工程或导出参数；当前范围可从桌面上下文读取。

桌面时间线鼠标预览按 `S` 或 `Shift+S` 开关并按用户保存偏好，默认关闭；时间标尺右键菜单也可切换。按 `N` 可切换时间线吸附，吸附会对齐片段边缘、字幕边界和序列帧网格。按 `P` 或 `Shift+N` 可切换主轨磁吸，默认开启且按用户保存；工具栏 `Magnet: On/Off` 也可切换。工具栏 `Linkage: On/Off` 控制 rides-on-footage 联动，默认开启并按用户保存。普通移动、换轨和主轨磁吸移动/插入时，其他未锁轨道上起点落在主轨片段内、且时长最多跨越一个主轨切点的片段会随宿主移动；原生拖动预览会显示这些 rider 的目标位置，锁定轨道上的 rider 保持原位。显式链接组仍整体同步，任何必需移动会触及锁定/转场占用片段时整笔编辑失败。删除联动默认开启：删除主轨宿主时会一并删除符合 rides-on-footage 条件的非音频 rider，配乐/人声保留；磁吸或波纹删除使宿主移动时，未删除的 rider 跟随宿主。MCP 的 `clip.delete`、`timeline.delete_clips` 和 `timeline.ripple_delete_clips` 可设 `linkage: false` 保持 rider 独立，桌面删除使用已保存的 Linkage 偏好。普通删除启用磁吸时，只收拢主视频轨被删除的时间段，其他轨道保持原位置；AI 可在 `clip.delete` 或 `timeline.delete_clips` 请求中设 `magnet: true` 获得相同的主轨删除语义；用 `clip.move` 或 `timeline.move_clips` 时可独立设置 `magnet` 与 `linkage`，并用 `pointer_us` 指定鼠标所在的插入位置。`clip.add` 磁吸插入也支持 `linkage`，桌面端读取用户偏好。字幕 cue 重映射、rider 冲突后的自动落轨仍待实现；启用 Linkage 时，修剪、波纹修剪、滑移和变速会按宿主源时间重定时 rider，禁用时保留其原时间线起点。主轨变速磁吸已按片段时长差推动参与链接轨道上的后续内容。启用 skimming 后，在时间标尺和轨道区域移动鼠标会异步预览吸附到序列帧的画面，播放头与工程 revision 保持不变；点击、播放、缩放/平移、离开时间线或窗口会清除临时预览。AI 若要精确查看帧，应调用 `preview.render_frame`，或在用户打开的桌面会话里用 `desktop.playback_control.seek`，不要依赖本机指针位置。

桌面剪辑可按 `I` 将当前播放头设为范围入点，按 `O` 设为出点；新端点与另一端之间保留合理的既有边界，并按帧对齐。先多选片段再按 `Shift+X`，可将范围设为所选片段在时间线上的最早起点至最晚终点。按 `Esc` 清除当前范围；若有曲线拖动、框选或范围拖动正在进行，第一次 `Esc` 只取消该手势。

## 修改

- 时间线缩放遵循 OpenFilm 快捷键：`+`/`=` 放大、`-` 缩小，`Shift+Z` 将序列全长适配视图；保留 `Ctrl+0` 作为全长适配别名。键盘缩放每步为 1.6×，并以播放头为锚点；鼠标 Ctrl+滚轮继续使用较细的 1.2× 步进。
- 整理素材库时，先用 `project.inspect` 确认目标 asset ID；调用 `asset.metadata.set` 以同一事务编辑 `display_name`、`notes` 和最多 32 个唯一 `tags`。桌面选中单个已登记素材后右键 **Edit Asset Metadata...**，标签一行一个；名称留空恢复文件名，备注留空清除。提交前确认 `expected_revision` 未过期。
- 需要在序列里新建可编辑动画时，先从 `timeline.inspect` 选择未锁定的 Video/Overlay 轨和目标 `sequence_id`，再用 `composition.create_clip` 一次创建按序列画幅初始化的空合成及时间线片段；`start_us`/`duration_us` 均为整数微秒，整笔操作可撤销。桌面 Layer Effects 检查器也可直接在播放头创建五秒合成。随后用 `layer.add` 添加文字、形状、图片/视频、SVG 或嵌套合成，通过 `layer.set_content` 修改内容、`layer.set_visual` 调整外观，使用 `animation.set_keyframes`/`animation.preset.apply` 制作动画，最后用 `preview.render_frame` 检查关键帧并调用 `render.start` 导出。桌面检查器还可从 Add Layer 菜单创建文字、矩形、椭圆或当前选中的图片/视频素材，编辑选中文字并删除图层。
- 新片段使用 `clip.add`，显式给出序列、轨道、源范围、播放速率和时间线起点；需要主视频轨磁吸插入时传 `magnet: true`，后续片段会按新增时长推动，链接成员一起移动。`linkage` 默认开启，可传 `false` 让符合 rides-on-footage 条件的其他轨片段留在原时间。
- 为时间线素材套用 OpenFilm In/Out/Loop 动画时，先读 `clip.motion_preset.catalog` 并按 slot 选 `preset_id`，再调用 `clip.motion_preset.apply`；它以 clip 原始局部微秒生成常规关键帧，In 对齐当前片段起点、Out 对齐当前片段终点，Loop 时长表示一个循环周期。同槽重新应用会先恢复旧预设快照再替换；用 `clip.motion_preset.clear` 单独清除 `in`/`out`/`loop` 槽，恢复覆盖窗口内的原关键帧并保留窗口外点。手动替换或移动关键帧会解绑对应属性快照；分割、修剪或变速后曲线保留但活动槽位快照会被移除。预设关键帧进入同一预览/导出轨迹；使用 `clip.animation.sample` 检查值，空 `keyframes` 仍会清除整条属性轨。注意循环展开最多 2,048 帧/属性，单周期不超过 10 秒。
- 同一序列多选片段需要共同修剪左/右边缘时，调用 `timeline.trim_clips` 一次提交 `{sequence_id, edge: "start"|"end", targets: [{clip_id, source_edge_us}]}`，最多 999 个目标。source edge 使用每片段自己的源时间；若选中链接组成员，其请求必须对应同一时间线边缘变化。原生时间线可对当前多选片段（允许跨轨）拖共同边缘并实时预览；松开使用同一原子、可撤销核心命令。
- 使用 `clip.move` 移动单个片段；对一个序列中的多片段设置不同的精确起点时，使用 `timeline.move_clips` 一次提交，避免逐条命令产生中间状态。`timeline.delete_clips` 可原子删除同一序列的多片段并保留空隙；`timeline.ripple_delete_clips` 删除后只在受影响的未锁定轨道闭合相应区间，若区间与未选中片段相交则整体拒绝。删除联动默认开启，会删除已删除主轨宿主的非音频 rider、保留音频 rider，并带动宿主移动后仍存活的 rider；传 `linkage: false` 可关闭。桌面端的 `Shift+Delete` 对选中组使用同一可撤销命令。`timeline.duplicate_clips` 可按指定新 ID 与起点原子复制多片段并保留属性/动画。批量移动、删除、波纹删除和复制最多处理 999 个片段，要求目标轨道未锁定，并对最终工程状态整体校验。使用 `timeline.slip_clips` 在保持片段时间线起点和时长不变时滑移源内容；`linkage` 默认开启并把骑乘片段重新映射到相同宿主源时间。使用 `clip.trim`、`clip.trim_start`、`clip.split`、`clip.duplicate`、`clip.delete` 完成其他结构编辑。用 `clip.set_playback_rate` 将片段及其显式链接组速度设为 0.1×–100× 的分数；它保留源区间和起点，更新片段长度并按新长度重定时关键帧与淡化包络。`linkage` 默认开启，可传 `false` 保持 rider 原位置；桌面端读取 Linkage 偏好。对主视频轨片段可传 `magnet: true`，按时长变化推动参与链接轨道上原片段结束点之后的内容；MCP 未传时默认关闭，桌面端读取用户磁吸偏好。必要时重新读取时间线，确认切分、修剪、速度和吸附后的边界。
- 时间线可按住 Shift 点击多个 clip/track 上的关键帧，再拖动任一选中点统一移动；桌面预览会按帧吸附并限制在所有选中片段的共同动画范围内。AI 使用 MCP `timeline.move_keyframes`，提交 `sequence_id`、`expected_revision`、`operation_id`、有符号 `delta_us`，以及 {track_id, clip_id, property, at_us} 数组；锁轨、目标越界、重复或失效关键帧会整组拒绝，目标时间与未选关键帧冲突时会替换目标。
- 收拢主画面轨道的前置及中间空隙时调用 `timeline.close_main_gaps`，无需猜轨道 ID；指定任意轨道则调用 `timeline.close_track_gaps`。两者都从右向左处理；主轨宿主移动时，启用 Linkage 会让符合条件的 rider 跟随同一源画面，MCP 可传 `linkage: false` 保持 rider 起点。收拢只作用于目标轨道和显式链接组；启用 Linkage 时，符合条件的其他轨 rider 会按宿主源时刻重新定位。锁定主轨或间隙参与已保存转场时会整笔拒绝。桌面快捷键为 Alt+Ctrl+Shift+Backspace。
- 使用 `clip.set_state` 与 `track.set_state` 控制片段/轨道启用、静音和锁定；`clip.set_state` 也可调整音量与声像（-1 左、0 中、1 右）；不要把静音误认为禁用。
- 导出音频 stems 前，可在轨道 More 菜单或用 `track.set_audio_role` 设置 `voice`、`music`、`sfx` 或 `footage` 分类；选择 `automatic` 可清除覆盖并恢复识别。使用 Export 菜单的 OpenFilm role stems 导出类别分组，或选择 per-track stems 逐轨导出；AI 可用 `audio.export_stems` 并设置 `group_by: track` 获得同样的按轨分组结果。逐轨导出忽略角色覆盖。
- 字幕 cue 用 `caption.set`/`caption.delete` 修改；`caption.set` 的 `cue.settings` 可保留 WebVTT `line`、`position`、`size`、`align`、`vertical`、`region` 等放置 token，空字符串清除放置设置；Win32 cue 检查器也可直接编辑该字段。翻译整轨时用 `caption.translate` 创建目标语言副本，原轨保持不变且翻译只通过校验后一次写入。常规字体、字号、行高倍率、文字/背景颜色、不透明度和字距使用 `caption.set_visual_style` 的结构化 `style` 字段（`opacity_percent` 为 0–100，`letter_spacing_px` 为 −64–64 px，`shadow_offset_x_px`/`shadow_offset_y_px` 为 −8–8 px，旧字段 `shadow_offset_px` 仍映射到 X，`shadow_blur_px` 为 0–8 px，`shadow_color` 使用支持的 CSS 颜色）；它只替换 QiCut 的视觉覆盖并保留导入/手写 CSS 规则。高级选择器或其他 CSS 仍用 `caption.set_styles` 替换该轨完整 STYLE 块。cue 级静态 `line-height` 支持 unitless、px、em、%（0.5–5 倍字号）；显式换行且通过保守行宽检查时，预览/导出会按行高定位（最多 256 行）。自动折行、`<br>`/行内 markup、动画、静态变换、region、带背景/阴影或 CSS blur 的多行 cue 保持 ASS 默认行距。对当前支持的 `::cue` 选择器和 CSS 属性，渲染器遵循 specificity、源码顺序与 `!important`；有效的 `!important` 会阻止同一属性的 keyframe 动画覆盖。该实现仍是受限子集，不是完整浏览器 CSS 引擎。对转写结果，可用 `caption.word_timing` 按顺序给 cue 中的 Unicode 文本片段写入绝对 `start_us`（毫秒精度）；空 `words` 列表清除时间标记。整轨未标注词时间时，先用 `caption.word_timing.auto` 按词长估计时间；再用 `caption.word_effect` 选择 OpenFilm 单词出场/强调效果，可指定六位十六进制高亮色。其他行内 markup 需要先从该 cue 移除。样式更新后调用 `preview.render_frame` 检查，CSS 属性按 QiCut 的 ASS 支持子集生效。
- AI 选择字幕静态外观前先读 `caption.look.catalog`，再用 `caption.look.apply` 和当前 revision 把 OpenFilm 的 `outline`、`bar`、`bold`、`yellow`、`clean`、`soft-box`、`white-box`、`yellow-box`、`news`、`variety`、`pink`、`blue-edge`、`gold`、`block`、`neon`、`cinema`、`type`、`thin` 或 `none` 应用到整条字幕轨。它保留作者 CSS、动画和词效，并可撤销。字幕面板 **Look / FX** 菜单也能应用相同预设。描边与投影颜色分别映射；ASS 边缘模糊近似 CSS 投影模糊。含不透明 cue 背景规则的轨道会优先保留字幕框并停用独立投影；字体栈、盒子圆角和内边距仍有渲染差异。
- 要按文字稿删掉片段时，先读取 `caption.transcript.inspect` 的各页；它返回当前 revision 下的零起始索引、字幕 cue ID、文字和绝对时间。未带内联时间戳的 cue 会作为一个可选段，逐词 WebVTT 时间戳则按相邻时间段返回。选好索引后用同一 revision 调用 `caption.transcript.cut_words`；它会把相邻选段合并，在所有未锁轨道删除画面/声音/字幕并向左波纹后续内容，一次事务即可撤销。索引在工程 revision 改变后失效；先重新读取文字稿再提交。
- 仅复制七项基础调色滑杆时使用 `clip.copy_color_adjust`；复制完整片段调色时使用 `clip.copy_color_grade`，它会复制基础参数、色轮、共享调色层引用及本地调色效果，并保留目标的输入变换与非调色效果。效果、视觉属性、淡化和关键帧仍使用各自专用工具。
- 原生桌面 Mask 页可循环选择 All/TL/TR/BR/BL 半径目标并分别微调 X/Y；All 同步四角，单角只改选中角。检查器会限制相邻边半径和，避免写入无效工程；MCP 可用 `clip.set_mask` 的 `corner_radii_percent` 字段对四角作精确批量赋值。
- 选中原生时间线片段后，可拖动画面/音频淡入淡出端点，斜坡会实时预览并按序列帧吸附；松开提交一笔可撤销编辑。音频手柄仅出现在支持音频的素材轨道，画面手柄仅出现在视频、叠加或合成画面轨道；MCP `clip.set_visual_fades` 与 `clip.set_audio_fades` 仍可分别精确设值。开始拖动前先选中片段，并确认要修改的是画面还是音频通道。
- `clip.set_crop` 只更新矩形裁切，边距为相对 fitted clip box 的 top/right/bottom/left 百分比；要清除裁切时把四边设为 0。原生 Inspector 的 Crop 页支持逐边微调和重置。
- 合成图层可用 `layer.set_crop` 独立设置相同的矩形 inset；它不会覆盖位置、尺寸、旋转、透明度、object-fit 或混合模式，预览和导出共用图层裁切结果。
- 如需交接到 NLE，可按单轨调用 `nle.export_edl`，或用 `nle.export_fcpxml` 将一整个序列导出为带本地素材链接的可编辑 FCPXML 1.10。FCPXML 会把原生/嵌套合成渲染成带 alpha 的 QiCut MOV；必须保留响应里的所有 `composition_media` 文件。EDL 支持单轨直切与相邻切点的 D 帧画面 dissolve/音频 crossfade，仍要求 1× 速度和单轨事件；精确 30000/1001 与 60000/1001 使用 drop-frame，其它受支持帧率使用 non-drop。FCPXML 可保留多轨剪辑、常用变换、变速、音量/音频淡化和 Basic Title 字幕。检查输出诊断，核对动画、画面淡化、裁切/蒙版、调色、效果、声像和 WebVTT 样式是否有损。FCPXML 会链接工程内注册素材，导入 FCP 后仍需确认素材位置。导入 EDL 前选定启用、未锁定且不会与现有剪辑重叠的目标轨道；外部 reel 必须映射到已登记 asset ID。`nle.import_edl` 按 FCM/帧率检查 drop-frame 标签并以一次事务写入全部剪辑；FCPXML 导入现支持一个匹配帧率/画幅的序列和显式资源/轨道映射，调用 `nle.import_fcpxml` 后需检查损失诊断。
- OpenFilm 静态 `--fx-ax`/`--fx-ay` 与 MCP `clip.set_anchor`、`layer.set_anchor` 使用相对适配框中心的像素偏移；旋转/缩放后需回读预览确认锚点运动方向。
- 片段用 `clip.set_keyframes`、合成图层用 `animation.set_keyframes` 写锚点动画，属性值是 `vector2` 的 x/y 像素偏移，范围各为 ±65536；锚点和缩放/旋转使用相同的片段或合成局部时间。
- OpenFilm `@keyframes` 可转换有限次视觉动画：次数需为 1–256 的整数，支持 normal/reverse/alternate/alternate-reverse，展开后每个动画最多 16,384 个关键帧。支持 `translate`、`scale`、`rotate`、`opacity`、`--fx-ax`/`--fx-ay` 及 `--fx-brightness`/`--fx-contrast`/`--fx-saturate`/`--fx-hue`/`--fx-grayscale`/`--fx-invert`/`--fx-blur`/`--fx-glow`（相应变量需在 CSS `filter()` 中被引用），支持 linear/ease/有界 cubic-bezier、step-start/step-end 和有界 steps(n, jump-start|jump-end)、零延迟或 `calc(var(--clip-length) - 时间)` 延迟，也可组合目标属性不冲突的多条动画。OpenFilm 约定 `left`/`top` 与 `width`/`height` 是静态几何，不能作为动画属性；位置和尺寸动画应用 `translate`/`scale`。缺失的起止值以静态片段值补齐；延迟动画需 `both` 填充，提前结束需 `forwards` 或 `both`。静态 CSS filter 支持 blur、通用彩色/偏移 drop-shadow、OpenFilm 居中白色 glow、brightness、contrast、saturate、hue-rotate、grayscale、invert；动态 blur/glow 0..64 px 均按渲染帧率采样。检查导入诊断处理冲突属性、无限/小数次、超预算关键帧、jump-none/jump-both step 位置和其他不支持的 CSS。
- OpenFilm clip-level `overrides` 的 `[in, out]` 秒值会转为画面透明度和音频包络；`clip.set_playback_rate` 保留淡入/淡出长度并将淡出终点跟随新片段边界，精确切分和源区间修剪保留包络偏移。用 `clip.set_visual_fades` 与 `clip.set_audio_fades` 独立调整。静态 iframe 页面 CSS 与 Studio `at` 覆写支持 tag、`#id`、`.class`、属性存在/等值/词包含/连字符/前缀/后缀/子串（含 ASCII 不区分大小写 `i`）组合选择器，以及后代、子级、相邻兄弟和一般兄弟关系，可用于受支持的 style/text/t/s/r 与文字拆分覆写；支持结构伪类、`:is()`/`:where()`/`:not()`/`:has()`、四类 nth 伪类筛选与有界选择器 CSS 转义（tag/class/ID/属性名和值及受支持伪类名称/参数；512 字节、16 个复合段、32 项列表、8 层嵌套）；交互伪类、伪元素、声明值内 CSS 转义、动态页面和不支持 CSS 会返回迁移诊断。检查 `project.import_openfilm` 返回的逐项诊断，确认页面图层已经转换。
- OpenFilm video clip 的静态 mode-3 cutout 通过 project.import_openfilm 转成共享预览/播放/导出效果。导入使用 OpenFilm RGB-derived 色度距离、smoothstep 阈值、3×3 RGB 引导边缘、收缩/扩张、邻域背景去污染和绿色溢色抑制；旧项目手动添加的 `ffmpeg_yuv` ChromaKey 保持兼容。FFmpeg 8-bit RGBA 中间量与 OpenFilm 浮点 shader 可能造成边缘覆盖和前景颜色差异；原生 Effects 行可轮换算法、similarity、softness；OpenFilm RGB 还可选 edge、shrink、despill，并用 +/- 调整当前字段；可在 MCP `clip.set_effects` 中选择算法和参数。模型抠像模式及激活的人像美颜仍需按 migration diagnostics 人工重做。
- 可在原生 Inspector 的 Blend 页或通过 `clip.set_blend_mode` / `layer.set_blend_mode` 设置 OpenFilm CSS 混合模式；渲染前查询 `engine.capabilities.render.supported_clip_blend_modes`。13 种逐通道模式和 4 种 HSL 非可分离模式均接入共享渲染图。
- 写入前确认最近 revision。每次成功后使用返回的新 revision；并发冲突时重新检查工程。

## Canvas 图片生成

- 用 `canvas.inspect` 读取 generation brief、入边、当前输出和项目 revision；先用 `service.list` 确认用户配置的图片服务 ID。
- 只对 `media_kind: image` 的 generation 节点调用 `canvas.generate_image`。调用可显式传 `service_id`/`model`，也可使用 brief 已保存的 provider/model；入边图片资产和已完成图片生成节点会作为引用，入边便签文本会拼入 prompt。
- 使用新的稳定 `operation_id` 执行一次预期生成。相同 operation ID 可回收已导入但未挂回节点的结果，不会重复请求已完成的 provider 调用；brief 在服务运行期间变化时，先检查返回资产再决定是否重新生成，不要把旧输出强行连到新 brief。
- 成功后回读 Canvas，确认 `active_asset_id` 和 revision，再将该 generation 节点接入 cut 节点并调用 `canvas.to_timeline`。视频、音频、配音和音乐 generation 节点目前不能通过此工具执行。

## 完成

回读时间线，确认目标时间段、轨道和源范围正确。用户要求成片时，使用 `render.start`、轮询 `render.get` 并报告最终输出路径与状态。


## Inline SVG page migration

When importing an OpenFilm static iframe page, retain an inline `<svg>` only when its elements and attributes fit QiCut's static vector subset. The importer serializes the SVG subtree with deterministic attribute order, validates local references, and creates one native SVG layer. It carries over the page node's static geometry, opacity, blend mode, masks, and supported CSS visual keyframes. Scripts, CSS inside the SVG, text nodes, embedded media, and external references remain diagnostics.

## 时间线片段音量

调整单个片段时，MCP 调用 `clip.set_state` 设置 `audio_gain` 并带当前 `expected_revision`。本机时间线也可悬停含音频的片段，在音量线上下拖动并实时预览，松开只写入一笔撤销记录。音频轨使用整块片段高度；含音视频片段在下方音频带显示，视频需已探测到音频流。该手势范围匹配 OpenFilm 0–500% 推子、−60 dB 静音底和 unity 吸附；Esc 或失去鼠标捕获会取消。
