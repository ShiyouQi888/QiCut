# QiCut：OpenFilm 完整复刻对照表

**目标：完整复刻 OpenFilm 的用户可见工作流与创作能力。** QiCut 使用 Rust 原生桌面应用、原生媒体引擎和 MCP；当前目录中的 0.1 工程只是起点，不能视为复刻完成。

参考范围来自 OpenFilm 仓库中的 `README.zh-CN.md`、`packages/openfilm/README.md`、`packages/openfilm/SPEC.md`、CLI、Studio 编辑器、桌面端、技能与插件规范。该表是后续开发和验收的主清单，完成项必须有代码、可运行流程和相应验收覆盖。

## 目标边界

OpenFilm 的影片格式允许任意 HTML/JavaScript、DOM/CSS、Canvas、WebGL 和动画库。QiCut 按“能力与工作流完整复刻”推进，但遵守无 Chromium、无 WebView、无网页影片运行时的既定约束：项目使用可版本化的原生场景图表达素材、镜头、图层、动画、字幕、效果和合成。对 OpenFilm `film.html` 提供读取、静态语义转换和迁移报告；不能静态转换的任意脚本或 WebGL 场景必须给出具体不兼容项，不宣称可以原样执行。QiCut 原生项目是可独立编辑、预览、渲染的完整格式。

## 功能对照

| OpenFilm 能力 | QiCut 完整目标 | 当前状态 |
|---|---|---|
| 开放影片格式：`film.html`、网页镜头、确定性 `frame(t)` | 版本化 QiCut 项目/场景格式；确定性时间采样；OpenFilm 静态导入器和逐项迁移诊断 | `qicut import-openfilm` 和 `project.import_openfilm` 可转换媒体片段、时间、速度、基本几何、音量、轨道状态及本地 WebVTT 字幕；媒体片段静态 mix-blend-mode 与 clip-level picture/audio fade overrides 已转换为片段透明度/音频包络；本地 iframe 的 `.html`/`.htm` 页面在带 `#t=in,out` 或字面量 `window.film.duration` 时可转成原生合成，支持绝对/固定像素定位文字、纯色背景、本地图片、字面量 `window.film.width/height`、meta viewport、透明度/旋转/object-fit/矩形 inset 裁切/17 种混合模式/2D 锚点、嵌入 CSS 动画及 tag/id/class 选择器的 style/text/t/s/r/文字拆分覆写；复杂布局、外部样式、脚本、Canvas、WebGL、嵌套页面和不支持 CSS 会逐项诊断，不执行网页或脚本 |
| 时间线轨道与剪辑：视频、图片、页面、音频、嵌套影片 | 多轨、多序列、媒体/合成片段；移动、分割、修剪、复制、禁用、锁定、隐藏、静音、吸附和撤销重做 | 片段添加、移动、精确时间边界切分、修剪、删除、复制及静态视觉属性命令；`clip.set_playback_rate` 可在 0.1×–100× 间修改视频/音频/合成片段速度，保留源范围和时间线起点，并按片段新时长调整视觉关键帧与淡化包络；MCP 和 Win32 检查器可编辑播放速度；复制保留源范围、速度、启用状态、增益、视觉属性和动画曲线；MCP 与原生 UI 可创建/重排轨道并删除空轨道，MCP 与桌面端均可设置轨道启停/静音/锁定；序列可创建、改名/改尺寸/改帧率/改音频采样率及删除，删除保留工程中至少一个序列；桌面端可创建、切换、确认删除和编辑序列设置（改动可 Ctrl+Z 撤销），MCP 提供 `sequence.create/update/delete`，均走 revision 校验与撤销历史；渲染按轨道顺序合成，片段禁用及音量已进预览/导出；桌面时间线支持点击/拖动播放头、片段移动与边缘修剪、垂直轨道滚动、Ctrl+滚轮或 Ctrl+± 缩放、Shift+滚轮/水平滚轮平移、Ctrl+0 适配；MCP 提供 `clip.trim`、`clip.trim_start` 和 `history.inspect/undo/redo`，桌面端提供 Ctrl+Z/Ctrl+Y；`clip.trim_start` 原子设置 source in、固定时间线右边界，并调整动画、画面淡化和音频淡化偏移；QiCut-History.json 跨重启保留最近 100 次撤销/重做快照和 10000 条操作回执；QiCut-Transaction.json 支持中断事务恢复；QiCut-Project.lock 在恢复、刷新快照和提交事务时短期持有，允许桌面与 MCP 同时打开并以 revision 冲突保护并发编辑；桌面端支持切换 Snap On/Off，拖动剪辑时按 8 像素范围吸附剪辑/字幕边界和序列帧网格，并显示跨轨道吸附参考线；MCP 的 `clip.move` 可选 snap 与容差，并通过相同领域规则吸附到剪辑/字幕边界和帧网格；完整专业轨道 UI 仍未实现 |
| 镜头布局与样式：位置、尺寸、旋转、裁切、object-fit、透明度 | 原生变换、锚点、裁剪、蒙版、混合模式、图层顺序、2D/3D 相机 | 视频/图片静态位置、尺寸、旋转、透明度、四边 rectangular inset 裁切及 contain/cover/fill 已进预览与导出；裁切可在项目中保存、由 `clip.set_crop` 独立更新，并由 OpenFilm importer 转换静态 CSS `clip-path: inset()`；剪辑片段位置/缩放/锚点/旋转/透明度动画已进预览/导出。合成图层已支持静态位置、尺寸、旋转、透明度、object-fit 和同一矩形裁切，可由 `layer.set_visual` 或原子 `layer.set_crop` 更新并进入合成预览/导出；工程格式保存 OpenFilm 17 种混合模式；片段/合成图层 MCP 独立命令与共享渲染图支持全部 17 种模式：13 种逐通道模式使用 alpha-aware source-over 合成，4 种 HSL 模式通过 CSS Lum/Sat/SetLum/SetSat 公式和 FFmpeg geq 逐像素计算；静态 2D 锚点可由 OpenFilm --fx-ax/--fx-ay、clip.set_anchor、layer.set_anchor 设置，锚点也可由关键帧控制；3D 锚点、圆角裁切、自定义形状蒙版和图层蒙版未实现；原生 Crop Inspector 可按边调整片段 inset，Blend Inspector 可浏览并选择全部 17 种模式 |
| CSS 动画与 overrides：关键帧、逐字/逐词动画、淡入淡出 | 可寻址属性曲线、插值、文本分词动画、可撤销覆盖层和确定性采样 | OpenFilm clip-level `overrides:[{fade:[in,out]}]` 已转换为画面透明度与音频包络，毫秒精度并在播放速率换算、精确切分和源区间修剪后保留原始时间；MCP `clip.set_visual_fades`/`clip.set_audio_fades` 可独立编辑，预览和导出使用同一时间采样。时间线片段可通过 `clip.set_keyframes` 设置位置/缩放/锚点/旋转/透明度曲线，Linear、Hold 和三次 Bezier 按片段局部时间进入预览/导出；Bezier 可配置 x1/y1/x2/y2，旧工程缺省为对称 ease-in/ease-out；切分保留动画时间。原生检查器可选位置/缩放/锚点/旋转/透明度以及亮度/对比度/饱和度/色相/灰度/反相/blur/glow 滤镜属性，在播放头写入或替换单个关键帧，并删除播放头对应的关键帧；使用与 MCP 相同的可撤销命令。OpenFilm CSS importer 支持单次动画、linear/ease/有界 cubic-bezier、零延迟或 `calc(var(--clip-length) - 时间)` 延迟，以及目标属性不冲突的多条动画；`translate`、`scale`、`rotate`、`opacity`、`--fx-ax`/`--fx-ay` 与 `--fx-brightness`/`--fx-contrast`/`--fx-saturate`/`--fx-hue`/`--fx-grayscale`/`--fx-invert`/`--fx-blur`/`--fx-glow` 转换为变换、透明度和 CSS 滤镜曲线（滤镜变量必须被对应 `filter()` 引用），缺失的端点使用静态基线。动态 blur 与 glow 均为 0..64 px，按渲染采样帧率执行 FFmpeg runtime filter commands；每个片段或合成渲染图（包含 motion-blur 分支）共享最多 1,000,000 个命令预算。OpenFilm 的 `left`/`top` 和 `width`/`height` 是静态几何，动画应使用 `translate`/`scale`；对布局几何的动画会返回迁移诊断。延迟动画要求 `both`，在片段结束前完成的动画要求 `forwards`/`both`；steps、反向/重复动画、同属性冲突和未支持属性返回迁移诊断。原生合成图层的位置/缩放/锚点/旋转/透明度、八类 CSS 滤镜关键帧和文本关键帧变化进入合成预渲染，支持嵌套合成；MCP `layer.set_content` 可在事务内替换文字、矢量形状、素材或嵌套合成内容，`layer.delete` 可删除图层及关键帧，`composition.delete` 仅在无时间线/嵌套引用时安全删除合成；配合 `animation.set_keyframes` 构成 AI 文字/图形动画闭环；动态变换按关键帧预留有界透明画布，超出 16384 像素层尺寸会返回错误；MCP 与原生 Animation 检查器均可编辑 Bezier x1/y1/x2/y2 控制点（0..1）；原生文字图层可通过 MCP `animation.set_text_split` 或 Win32 Animation 检查器的 TEXT 页使用 fade/rise/pop/blur/typewriter/drop 六种拆分预设，按字符/词/行切分并选择 in/out、forward/reverse/center/数量播种随机顺序；OpenFilm 默认时长和 stagger 已进入工程模型与渲染表达式，最多 2048 单位，预览与导出共享同一逐单位时间表；文本值关键帧不能与拆分动画同时启用。复杂 DOM-selector overrides、自动关键帧和依赖浏览器布局的网页样式仍未实现 |
| 视觉效果：滤镜、模糊、发光、色调、去背、美颜、人像优化 | 类型化效果图；可组合参数；本地推理、版本固定模型、缓存和预览/导出一致 | 媒体片段可通过 MCP 设置最多 64 项的有序亮度、对比度、饱和度、伽马、色相、box/Gaussian blur 与 OpenFilm 85% 白色居中 drop-shadow glow（边界按 4× sigma 扩展）与 CSS brightness/contrast/saturate/grayscale/invert 栈；项目校验约束范围，模糊半径按画面尺寸再次检查，预览/导出共用效果滤镜；MCP 可通过 media.lut_import 注册 3D .cube LUT 并在效果栈引用；原生检查器可添加、增量调整、删除上述效果并滚动检查效果栈，与 MCP 共用可撤销领域命令；自定义参数/颜色/偏移的 drop-shadow、遮罩/抠像/美颜/本地推理和效果缓存未实现；OpenFilm `--fx-glow` 动画已导入并按渲染帧率执行共享 FFmpeg 运行时滤镜；可自定义参数的完整 drop-shadow 动画仍未实现 |
| 调色：色轮、曲线、示波器、`.cube`/`.ctf`/`.clf` LUT | 原生色彩管理、LUT/OCIO 处理、示波器和可编辑调色节点 | 片段基础调色七项、项目化 OpenFilm 阴影/中间调/高光 RGB/master 色轮、四通道 RGB 曲线、八通道 OpenFilm 色相曲线和项目化 3D .cube LUT 已进入工程模型。Color、Color Wheels 和 Effects 检查器可编辑色轮与曲线；MCP `clip.set_color_adjust`、`clip.set_color_wheels` 和 `clip.set_effects` 提供同一可撤销事务。色轮与 RGB 曲线生成共享预览/导出的 4096 项 1D LUT；色相曲线移植 OpenFilm OpenColorIO 样条与 log-style HSY 算法，生成共享 33³ 3D LUT，全部经 SDR sRGB 与 ACEScct 往返。原生 Effects 检查器现有八通道曲线控制点图，可点击添加、拖动与右键删除控制点，并通过同一可撤销命令写入工程；仍缺完整 OCIO 输入/输出色彩变换、Scopes、自由曲线切线/样条控制、节点图、匹配调色及 `.ctf`/`.clf` 导入 |
| 音频：多轨混音、音量、变速保音高、淡化、响度、波形 | 原生播放/混音、采样级时间、增益/声像/淡入淡出、波形、响度分析和导出 | 多音轨基础混音、片段 gain 和基于 FFmpeg atempo 的速度已进预览/导出；`clip.set_audio_fades` 设置时间线时长淡入/淡出，变速后应用，精确切分会保留原始包络时间偏移；OpenFilm clip-level `overrides:[{fade:[in,out]}]` 的毫秒精度音频淡化导入到音频包络并可用于音频/视频片段。MCP `media.waveform` 返回缓存的 min/max/RMS 振幅数据；桌面音频轨可异步分析并绘制源区间波形，复用项目缓存；播放速率可经 clip.set_playback_rate 与原生检查器在 0.1×–100× 间编辑，FFmpeg atempo 链保留音高；`audio.loudness_analysis` 可测完整序列或时间区间的 EBU R128 integrated LUFS、LRA 和 true peak；原生导出菜单提供 -14 LUFS MP4 一键归一化；CLI `--loudness-lufs` 与 MCP 导出参数可设置 -70..-5 LUFS。所有视频导出均使用 OpenFilm 默认 0 dB gain bus 与 -2 dBFS ceiling；响度目标导出以 48 kHz 浮点 PCM 测量混音，移植其 12-tap FIR true-peak 检测、3 ms lookahead、20 ms hold、60 dB/s release，并按目标调整 gain；H.264/QTRLE 视频只渲染一次，AAC 编码后最多三轮测量校正并原子提交，结果标明是否在 ±0.5 LU 与 -1 dBTP 内。声像已实现为 -1..1 stereo balance，进入兼容旧工程的项目模型、共享可撤销命令、MCP `clip.add`/`clip.set_state`、原生 Inspector 与 FFmpeg 渲染；桌面和 MCP 共用同一范围校验。 |
| 字幕与语音文字：WebVTT、词级时间戳、语言、caption 样式 | 导入/编辑/翻译字幕、词级时间轴、字幕安全区与原生排版/动画 | 项目模型保留 WebVTT 文件头、NOTE/STYLE/REGION 块、cue source ID、时间、文本、cue placement settings，以及 OpenFilm track 的 language/label；MCP `caption.import_vtt`/`caption.export_vtt` 与 OpenFilm 静态导入器保持这些文件级元数据往返，cue ID 会同时保留 QiCut 工程唯一 ID 和 WebVTT source ID；新增 MCP `caption.set_styles` 可单独、可撤销地替换字幕轨 STYLE 块而不改 cue。共享渲染器为每条启用字幕轨生成独立 ASS，支持 `::cue`/cue-ID、tag/class、voice、language 选择器，以及静态 color/background、font、weight/style、decoration、opacity 和 text-shadow；line/position/size/align 与基础 REGION viewport/anchor/clip 进入 libass 渲染。该实现是可映射到 ASS 的 CSS 子集：除静态样式外，带内联 WebVTT 时间标签的 cue 还支持 `:past`/`:future` 状态切换，并在时间戳边界分段渲染；仍不支持完整 CSS 级联、所有 CSS 属性、`@keyframes`/动画曲线、REGION scroll-up 或字幕视觉工作台。词级时间戳可保留并驱动样式状态，独立词级编辑与字幕翻译尚未实现；运行时 FFmpeg 必须包含 libass `ass` filter |
| 放映/Review 编辑器：逐帧查看、时间点/区间/画面区域指示给 AI | 原生审片器；时间码、区间标记、画面圈选、批注与可供 MCP 读取的选择上下文 | 项目模型持久化时间点/区间批注和归一化画面矩形；MCP 提供 `review.inspect`、`review.annotation.set/delete` 和有序回复创建、更新、删除，共用 revision、撤销重做和事务恢复。原生 Review 工作区支持按序列浏览、跳到批注时间、创建/编辑/解决/重开/删除，并可在预览上拖拽画面区域；线程可滚动浏览，选中回复后可编辑或删除，也可新增回复；原生预览按钮和 MCP 的 `preview.step_frame` 已按序列帧率逐帧定位并渲染；桌面选择上下文由 MCP 工具与只读资源提供 |
| 剪辑编辑器：预览画布、完整时间线、属性面板、字幕/配音轨 | 原生专业时间线、预览/检查器/媒体面板/快捷键/拖放/缩放/选择和编辑历史 | 原生 Win32 初版支持创建/打开项目、导入媒体和 WebVTT、素材列表搜索/筛选/异步图片视频缩略图与选中素材放置到播放头、片段选择/拖动/复制/边缘修剪、字幕块选择/删除/文本与起止时间编辑、播放头新增字幕 cue、切分、轨道管理、单帧预览和 MP4 导出。时间线具有可点击/拖动的时间标尺与播放头、垂直轨道滚动，支持 Ctrl+滚轮/Ctrl+± 缩放、Shift+滚轮和水平滚轮平移、Ctrl+0 适配。选中片段后，检查器可切换 Animation、Color、Effects、Blend、Crop、Anchor 页；Color 页可调节/重置七项基础色彩参数，Crop 页可逐边调整或重置矩形 inset，Blend 页选择全部 17 种模式；Effects 页可管理基本效果与 3D .cube LUT（导入、应用和移除未使用项）；MCP 与桌面共用可撤销领域命令。视频/叠加片段还可编辑 X/Y（每步 10 px）、透明度（5%）、旋转（5°）与尺寸（10%），并在播放头写入/替换或删除位置、缩放、锚点、旋转、透明度关键帧。Animation 检查器支持位置、缩放、锚点、旋转和透明度的精确数值输入，并可选择 Linear、Hold 或 Bezier 缓动：Set 在播放头写入关键帧，Static 仅在属性没有动画时更新基础变换；缩放值是相对序列尺寸的 x,y 比例。原生 UI 可切换关键帧值与 Bezier 控制点编辑，使用逗号分隔的 x1,y1,x2,y2 数值（0..1）；MCP `clip.set_keyframes`/`animation.set_keyframes` 提供相同控制点。有关键帧的视觉属性通过时间线局部时间采样；静态属性、调色、效果、裁切、关键帧和字幕 cue 通过与 MCP 共用的领域命令修改，Ctrl+Z 可撤销。Snap On 时桌面拖动同时考虑剪辑/字幕边界与序列帧网格，并在时间线上显示跨轨道吸附参考线；MCP `clip.move` 复用同一领域算法；MCP 提供 `clip.trim`/`clip.trim_start`、字幕 cue 编辑及 `history.inspect/undo/redo`；历史持久化、事务恢复与工程锁已实现；无浏览器/WebView；3D 变换、圆角裁切/蒙版、完整字幕 CSS 工作台和完整时间线工作台仍未实现 |
| Canvas 编辑器：白板、笔记、图片、视频和音频素材编排 | 多画板、节点/卡片、连线、分组、批注、素材生成并送入时间线 | 工程格式已持久化多画板、便签、注册素材引用、分组、生成任务草案、cut 顺序节点和有序连线；MCP 提供 `canvas.inspect/create/delete/edit`，批量编辑经 revision 校验、完整工程验证和可撤销事务提交；`canvas.to_timeline` 按 cut 输入连线顺序，把已注册媒体或已完成生成节点的活动输出以连续片段添加到匹配轨道，使用共享撤销/重做事务。每个画板可被 MCP 只读资源发现/读取。原生 Win32 Canvas 工作台已支持画板切换/新建/删除、便签/素材/cut 卡片、拖动、多选连线、创建/解散分组及带成员整体拖动、便签编辑、创建/编辑图片生成 prompt 与标题、将 cut 节点加入当前序列；生成草案尚不能调用 Provider，图片/视频素材卡现以后台队列生成或复用有界缓存缩略图；尚缺连线驱动的素材生成 Provider、画板模板/历史 |
| Color 编辑器 | 原生调色工作台、色轮/曲线/示波器/Log 与 LUT 支持，预览和导出同管线 | 片段基础调色与共享渲染/MCP 命令已实现；三区色轮、master/red/green/blue RGB 曲线、hue-hue/hue-sat/hue-lum/lum-sat/sat-sat 色相曲线及其三个 OCIO 扩展曲线均存入工程并进入撤销历史。原生 Effects 检查器可选择 RGB 与八种色相曲线，并使用控制点图点击添加、拖动和右键删除非端点；Esc 或失去鼠标捕获会取消未提交预览；每次拖动只提交一条带 revision 校验的可撤销工程命令。MCP 可原子替换八条完整曲线。色相曲线采用 OpenFilm OpenColorIO hue spline 与 log-style HSY，在 SDR 图像域生成共享 33³ 3D LUT。Scopes、自由曲线画布、ACES 输入/输出变换、完整 OCIO 色彩管理、节点图与色彩匹配仍未实现 |
| 媒体库：文件夹、链接不复制、位置重连、免费音乐/音效/语音/贴纸 | 项目内/外素材库、探测、缩略图、代理、波形、搜索、重连、授权来源与缓存 | MCP 可离线搜索调用方明确指定的本地文件夹（拒绝 UNC，跳过符号链接，遍历深度 8、最多 20,000 项），搜索结果可交给 `media.import`；另内置 20 个 OpenFilm CC0 音效，`media.library_search/take` 支持中英文检索、复制登记和工程内来源/许可证记录；原生 Win32 工具栏的 CC0 SFX 菜单可浏览并把所选音效异步导入、放到可编辑音轨。还支持媒体探测、同类型资产重连、`media.thumbnail` 图片/视频有界 PNG 与 `media.waveform` 音频/视频 1–60 Hz min/max/RMS；项目缩略图缓存上限 512 MiB、波形缓存上限 256 MiB。桌面素材栏可按名称/路径/类型过滤、滚动浏览、把选中素材放到播放头，或为稳定资产 ID 选择替换文件并异步探测/重连；主素材栏与 Canvas 卡片异步显示缩略图并共用有界缓存。远程检索/下载、音乐/语音/贴纸及图片/视频生成、代理、持久索引和授权目录管理仍未实现 |
| `openfilm get`：从用户服务取得配音、音乐、音效、转录、图像、视频 | 可插拔 Provider API；搜索/生成/下载 job；用户凭据安全存储；素材来源与授权记录 | 尚未实现远程 Provider API、服务凭据及搜索/生成/下载 jobs；CLI/MCP 已可离线检索用户指定本地素材，并检索、复制 OpenFilm 附带的 20 个 CC0 音效到工程，保留来源/许可 |
| CLI：帮助/技能手册、`open`、`look`、`render`、`get`、`doctor` | `qicut` 命令族：项目创建/打开、校验/检查、预览/渲染、素材获取、诊断、批处理 | 有 `qicut-init` 与 doctor/inspect/validate/import-openfilm/preview/render/get；qicut open 可打开本机原生桌面，qicut look 可用共享渲染引擎生成带时间码的整序列、区间或指定时刻 PNG 联系表；get 覆盖有界本地目录检索、CC0 音效检索/取用及带 revision/幂等事务的本地媒体导入；媒体直看、远程 get/provider、skills/publish、安装更新及批处理仍未实现 |
| Skill/SYSTEM_PROMPT：让多种编程智能体理解制作工作流 | QiCut system prompt、按任务分类的 QiCut skills、安装/发现/版本管理和上下文读取 | 已新增 MCP-first QiCut-SYSTEM-PROMPT.md 与 editing/animation/review/media-render 四份内置技能；CLI 可输出 prompt/skills/skill，MCP 提供只读版本化资源。技能安装、自动发现、升级/卸载和外部 agent 配置仍未实现 |
| 社区插件：新编辑器、连接器、Workbench、MCP 服务、命令、资产包 | 版本化插件 SDK/manifest、权限声明、隔离运行、Workbench 扩展和命名空间 MCP tools | 未实现 |
| 社区素材与示例：音乐、音效、转场、效果、文字、贴纸、模板、完整项目 | 可检索/安装/更新/卸载的本地与远程目录；签名/来源/许可信息；示例项目 | 未实现 |
| 桌面 AI 智能体：Claude/Codex/ACP、用户自带密钥、会话和协作 | 原生 AI 工作区；ACP/可插拔 Agent；会话、流式输出、文件/项目上下文、操作确认和审计 | 无桌面应用 |
| AI 与编辑器协同：AI 改动实时可见，人类修改被 AI 继续使用 | UI、CLI、MCP、Agent 共用同一领域命令和 revision/事件流；没有旁路文件写入 | 桌面与 MCP 可同时打开同一工程；Win32 UI 每 250ms 检查外部 revision 并刷新，MCP desktop.selection_context 与 qicut://projects/{project_id}/desktop-context 暴露含工作区、序列、播放头及片段/字幕/Review/素材/Canvas 选择的只读快照，快照带 3 秒新鲜度；新增 desktop.playback_control 通过令牌校验的本机回环端点控制桌面播放、暂停和定位；项目变更经共享 revision、事务与撤销历史传递 |
| 导出：范围、4K、alpha、motion blur、音画编码 | 可取消/可恢复 render job；进度/日志；临时输出成功后原子落位；预设与批量导出 | 初版时间线预览与 H.264/AAC MP4 导出；现支持 `alpha: true` / `qicut render --alpha` 以透明序列底色输出 lossless QTRLE/ARGB MOV，并保留 AAC 音频；`four_k: true` / `qicut render --4k` 可输出宽 3840 像素的视频，MCP/CLI 的自定义 `scale` 支持 0.1–8 倍且优先于 4K 默认缩放；原生 Export 菜单提供 4K MP4 入口，并可导出选中片段覆盖的 MP4 时间范围；MCP/CLI 同时指定 `from_us` 与 `to_us` 时，可按微秒半开区间 `[from_us, to_us)` 导出并同步裁剪、复位音画时间戳，范围必须位于序列时长内；`motion_blur: true` / `qicut render --blur` 通过共享渲染图在 1–64 个居中时间采样间累积视频帧，默认 8 samples、0.5 帧 shutter，MCP/CLI 可调整；alpha 输出按预乘通道累积，音频保持原序列采样率；MCP 结果返回实际采样数和 shutter；工程保存 OpenFilm 17 种混合模式，片段/合成图层 MCP 独立命令及共享 FFmpeg 渲染支持全部 17 种模式；13 种逐通道模式使用 alpha-aware source-over，4 种 HSL 模式通过 CSS Lum/Sat/SetLum/SetSat 公式和 FFmpeg geq 逐像素计算；原生 Blend Inspector 页及 MCP 使用同一可撤销 `SetClipVisual` 命令；MCP 的 `render.start/get/list/resume/cancel` 提供 revision 固定、实时百分比、取消和成功后提交输出；`QiCut-Render-Jobs.json` 持久保存最多 100 条任务与可重试任务的完整固定工程快照，重启后将活动任务标为 interrupted，`render.resume` 从头重新渲染固定快照（不支持 FFmpeg 帧级续跑），每项目最多 2 个并发任务；项目级导出预设支持持久创建/列出/更新/删除，MCP 可按保存的 MP4/alpha、尺寸、范围、motion blur 与响度配置启动固定参数任务；批量导出支持最多 20 个不同预设输出的原子校验/提交、项目级持久 FIFO 调度（最多 2 个并发）、批次状态汇总与取消，单项可独立恢复；静态片段变换、基础片段效果、WebVTT 字幕、静态 CSS 字幕子集、原生图层/嵌套合成及位置/缩放/旋转/透明度/文本关键帧已接入共享序列渲染计划；动态变换使用有界透明画布，超过 16384 像素层尺寸会报错；合成依赖使用临时 QTRLE 中间文件；FFmpeg 构建需带 libass `ass` filter；FFmpeg 帧级续跑尚未实现 |
| NLE 交接：Final Cut Pro、Premiere、DaVinci Resolve | 按实际可移植能力实现 FCPXML/EDL 等导入/导出，并记录不支持特性 | 未实现 |
| 安装、平台发行、更新与诊断 | Windows/macOS/Linux 安装包、版本迁移、更新渠道、崩溃诊断和可重现报告 | 未实现 |

## 交付顺序与完成门槛

### 原生播放当前状态

桌面 Play/Pause 和空格键启动原生 A/V 播放。FFmpeg 将共享序列音频图流式解码为 48 kHz 立体声 PCM，QiCut 逐块应用与导出相同的真峰值限制器，再由 WinMM 环形缓冲输出；播放头读取 waveOut 设备采样位置。独立画面线程依据音频时钟抽取预览帧，渲染落后时跳过过时采样；每帧仍由 FFmpeg 单独渲染，因此高负载工程下画面可能落后，尚非连续实时视频解码。暂停、定位、编辑、切换序列及关闭窗口会取消解码并清空设备队列。MCP 工具 `desktop.playback_control` 可对当前打开的工程执行播放、暂停和微秒级定位，使用只绑定本机回环的会话令牌端点；连续视频解码仍未实现。

### 0. 工程可信度

- 完成 Cargo workspace 编译、格式、lint 和 CI；所有领域命令有可维护的模块边界、稳定错误码和 schema migration。
- 项目事务有持久历史、undo/redo、幂等、崩溃恢复和跨进程写入冲突保护。
- 这是当前首要门槛；本阶段已完成 workspace 编译和 Clippy 检查，测试套件与 CI 尚未建立。

### 1. 素材、CLI 与项目生命周期

- 实现 `qicut doctor`、`project inspect/validate`、媒体探测、缩略图/波形、素材重连和安全导入。探测、重连、安全导入、缓存缩略图和分段波形已接入 MCP；桌面支持异步媒体导入和重连，音频轨使用后台工作队列绘制波形；代理、索引与完整 GUI 素材工作流仍待实现。
- 定义代理/缓存生命周期和项目包迁移；MCP 可完成同一素材流程。

### 2. 原生预览与导出闭环

- 首批支持视频、图片、文本、矢量形状、时间线、变换、关键帧、淡化和基础混音。
- 一个原生 render graph 同时服务画面预览、MCP 单帧检查、代理和最终导出。
- 命令行可以创建项目、放入素材、生成动画、渲染视频；重复 seek 到同一时间得到一致画面。

### 3. 原生桌面创作工作流

- Review 已支持逐帧步进、批注区域，以及通过 MCP 和桌面工作区浏览、新增、编辑、删除有序线程回复；仍需继续完善 Edit、Canvas、Color 工作台。
- 人类可通过 UI 改片，AI 可通过 MCP 读写同一项目；播放头、时间线选择、Review 区域与桌面选择上下文已可互通。
- 日常剪辑、文字/动画、字幕、声音、调色、撤销和保存都有完整闭环。

### 4. 高级媒体能力

- 完善 LUT/色彩管理、字幕与词级时间、保音高变速、人物分割/去背和可选美颜。
- 每个 AI/视觉模型有固定版本、来源/许可、校验和、缓存、取消、资源上限及离线行为。
- 预览与导出通过同一节点语义，输出差异有明确容差和回归样例。

### 5. AI 服务与智能体桌面

- 完成 Provider 接口与凭据管理，支持用户授权的媒体搜索/生成/语音/转录服务。
- 完成桌面 Agent 连接、会话管理、工具授权、审批、审计和 MCP 配置。
- 提供项目上下文、制作手册和模块化 QiCut Skills；整部短片可以由 AI 从素材到导出操作完成。

### 6. 插件、社区和发行

- 完成插件/资源包 schema、权限沙箱、兼容策略、发现/安装/卸载和示例库。
- 完成跨平台安装、升级、诊断和迁移；Windows/macOS/Linux 的打包与产品流程可重复。

### 完整复刻验收

- 至少用一套真实 OpenFilm 项目覆盖：项目读取/迁移、字幕、动画、视觉效果、音频、调色、画布批注和导出，并对每个不能原样迁移的网页行为给出可理解诊断。
- 人类可在 QiCut 原生 UI 完成一部完整短片；AI 可仅经 QiCut MCP 完成同等创作流程，包括读取、剪辑、动画、校验、预览、导出和任务状态查询。
- `qicut` CLI、原生 UI、MCP 和插件调用对同一命令产生相同项目变更与错误语义。
- 未实现的能力不得出现在 `engine.capabilities` 的 `available` 列表；完整复刻完成前项目状态始终标为“进行中”。

## 当前开发基线

当前 QiCut 有项目 JSON 初版、片段/合成/关键帧/字幕 cue/Review 批注命令、位置/缩放/旋转/透明度动画、轨道创建/移动/空轨删除与状态命令、持久化撤销/重做与操作回执、stdio MCP、FFprobe 探测、基础 doctor/inspect/validate/import-openfilm/preview/render CLI，以及视频/图片/音频/字幕预览、H.264/AAC MP4、透明 QTRLE/ARGB MOV、3840 像素宽 4K 和自定义比例缩放导出。位置/缩放/旋转/透明度关键帧、片段复制、七项基础片段调色、基础 typed color/blur 效果栈、音量、可跨切分保留包络的时间线淡入/淡出、禁用片段、轨道控制、WebVTT cue 导入/导出/编辑、最近 100 次 undo/redo、跨重启 10000 条操作回执、Review 批注及 OpenFilm 媒体、本地字幕静态导入和 clip-level audio fade overrides 已接入共享工程；时间线切分保留片段动画时间。合成图层支持文字、矩形/椭圆/线条、图片/视频和嵌套合成，图层静态变换、裁切和 2D 锚点可经 `layer.set_visual`、`layer.set_crop`、`layer.set_anchor` 更新，文字/形状/素材/嵌套合成内容可经 `layer.set_content` 更新；文字图层可经 Win32 TEXT 检查器或可撤销 MCP `animation.set_text_split` 设置 fade/rise/pop/blur/typewriter/drop 六种拆分动画（字符/词/行、四种顺序、in/out），预设默认时长与 stagger 可直接省略并由引擎解析，预览与导出共享逐单位动画时间表；位置/缩放/旋转/透明度动画及文本关键帧变化进入透明通道中间渲染，动态变换为旋转和缩放范围预留有界透明画布，超出 16384 像素边界会返回错误，循环嵌套会被拒绝。原生 Windows Win32 工作台覆盖项目新建/打开、媒体与 WebVTT 导入、素材过滤/滚动/异步图片视频缩略图/播放头放置、字幕块显示与 cue 文本/起止时间编辑、播放头新增 cue、Review 批注列表/创建/编辑/解决/删除/时间跳转与预览画面区域拖拽、时间线时间标尺点击/拖动播放头、缩放/平移/垂直轨道滚动、片段移动和边缘修剪、切分/删除、音频波形、检查器增量编辑位置/尺寸/旋转/透明度/增益/声像与七项基础调色及基本视频效果，并在播放头写入/替换/删除位置、缩放、旋转、透明度关键帧；Ctrl+Z/Ctrl+Y、轨道管理与启停/静音/锁定、预览和导出也已接入。MCP 新增 `clip.trim_start`，以单个事务设置 source in、固定时间线右边界并调整动画和音频淡化偏移。Canvas 已支持多画板工程模型、MCP 编辑和有序 cut 节点切入时间线；Win32 工作台现可切换/新建/删除画板、创建并拖动便签/素材/cut 卡片、多选连线、创建/解散分组及带成员整体拖动、编辑便签和图片生成 prompt/标题并把 cut 节点加入当前序列；Canvas 图片/视频素材卡现以后台队列生成或复用有界缓存缩略图；生成 Provider/执行、模板与历史仍未实现。Review 批注有序回复已接入 MCP 与原生工作区；桌面选择上下文由 MCP 工具与只读资源提供。字幕样式已有静态 CSS 到 ASS 的 cue/tag/class/voice/language 选择、常用字体/颜色/装饰、cue 定位和基础 REGION 转换；内联 WebVTT 时间标签可驱动 `:past`/`:future` 状态并按时间戳分段渲染，但任意 `@keyframes`/CSS 动画曲线、完整布局与字幕视觉工作台，以及页面/脚本转换、高级 effects、项目迁移、Canvas 生成 Provider/模板历史与完整 Color 工作台仍未实现。源码已编译，UI 交互尚未人工验证，也不是完整编辑器。撤销历史通过 QiCut-History.json 跨重启保存，QiCut-Transaction.json 用于恢复中断提交；QiCut-Project.lock 对快照刷新、恢复和每笔事务短期加锁，支持桌面与 MCP 共享写入；不遵守该锁的外部编辑器仍可能并发写入；字幕渲染需要含 libass `ass` filter 的 FFmpeg 构建。2026-11-26 本轮 offline `cargo build --workspace` 与严格 Clippy 通过；测试套件与 CI 尚未建立。下一步继续逐项推进，不以文档或 capability 名称代替已交付实现。
