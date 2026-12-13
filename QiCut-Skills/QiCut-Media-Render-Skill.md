# QiCut Media and Render Skill

## 素材

- 用 `media.probe` 检查媒体；`media.import` 将本机文件复制到工程并登记资产；`asset.relink` 为已有资产 ID 接回替代文件。
- 对静态图片去背时，先确认工程已有源图片资产并选择新输出 `asset_id`，然后调用 `media.cutout_background`。工具会在本机运行已校验的 BiRefNet Lite 模型，将透明 PNG 作为新受管资产导入并保留 provenance；首次使用会下载固定版本模型。
- 对视频抠像先用 `media.cutout_video_preview` 检查候选帧和模式，再调用 `media.cutout_video_background` 批量生成 Alpha 素材。预览接收当前 `expected_revision`、已登记视频 `asset_id`、`time_us`、可选 `mode`、`edge`、`shrink`、`max_edge`；模式 3 还可设 `key_color`、`key_tolerance`、`key_softness`、`despill`。MCP 返回透明 PNG 和所选帧/蒙版元数据；不生成预览文件或工程资产，也不改工程 revision。首次使用可能在 QiCut 本机模型缓存中下载固定模型。默认长边 960、最高 1280。它只处理单帧，因此不应用 `temporal_stability`，也不代表实时视频预览。原生桌面可在素材栏选中视频后，使用 Clip Tools > Preview Selected Video Cutout Frame 选择模式；优先取该素材在当前播放头处的源帧，没有匹配片段时回退到首帧。棋盘格画面只替换主预览，不创建工程资产或修改 revision。
- `media.cutout_video_background` 支持 OpenFilm mode 0（MediaPipe 人像快速分割）、mode 1（默认，随程序打包 MODNet 人像）、mode 2（BiRefNet 主体）、mode 3（无需模型的全分辨率色度键）和 mode 4（MODNet 粗蒙版 + ViTMatte trimap 边缘细化）。模式 4 首次使用时下载固定的 1K 模型并校验长度与 SHA-256。`edge`（0..1，mode 0 默认 0、其他默认 0.25）控制图像引导边缘平滑，`shrink`（-1..1，默认 0）收缩/扩张 Alpha；`temporal_stability` 可对相邻帧做 RGB 门控平滑，但不是光流跟踪。批处理最多 600 帧/60 fps、最长 30 分钟，模型模式每帧最高 128 MP，色度键每帧最高 16,777,216 像素；输出带 Alpha 的 QTRLE/ARGB MOV 并保留 AAC 音轨。抠像不会覆盖源素材；批处理带 revision/operation provenance，相同源/输出资产 ID 和 operation_id 必须连同相同模式/参数重放，才能取回原结果。实时时间线预览、光流跟踪和人像美颜仍未实现。
- 原生素材栏也可选中资产并使用 Relink Selected Asset；替换文件必须与原资产保持相同媒体类别，UI 会异步探测并保留稳定资产 ID。
- `media.search_local` 仅搜索用户指定的本机目录，结果应交给 `media.import`；它拒绝网络共享路径并限制遍历范围。
- 需要搜索 Pexels 或 Pixabay 图片/视频时先通过 `service.list` 选择已经保存密钥的服务 ID，再用 `media.search_remote` 指定 provider、media_type、query 和可选 provider_filter。让用户选定结果后，用相同 provider/service_id/media_type/remote_id 调 `media.take_remote`，并原样带回 Pixabay 的 query/provider_filter；填入最新 project revision、唯一 asset_id 和 operation_id。QiCut 会重新确认远端 ID、限制 CDN 来源并将文件复制进工程，记录页面、许可和作者。不要在参数中传密钥、URL，也不要自动重试下载/入库。
- 浏览 OpenFilm 内置音乐、音效与贴纸时，先调用 `media.library_browse`（只提供 `project_id` 可发现类别和分组；再提供 `category`、`group` 分页读取素材），或用 `media.library_search` 按词搜索；选中候选后可调用 `media.library_preview` 试听音频或查看封面/贴纸海报（只读，不改动工程），确认许可证、时长和素材类型后，再调用 `media.library_take` 将资源登记到工程。原生 Library 菜单可先预览音乐封面/贴纸海报并试听音频（不改动项目，可随时停止），再明确添加资源。
- 需要调用用户自有 API 时先用 `service.list` 选择已配置 ID，再按任务使用 `audio.transcribe`、`audio.voice_catalog`、`audio.synthesize`、`image.generate` 或 `service.call`；密钥保存在 Windows DPAPI settings，不要要求用户把密钥贴进调用参数。转写可选择已登记的音频或视频 `asset_id`，QiCut 会先提取并规范音轨；使用 `provider: groq` 或 whisper-large-v3-turbo/whisper-large-v3 时使用 Groq 词级对齐；使用 `provider: mimo` 或 `model: mimo-v2.5-asr` 时，FFmpeg 可分析时，MiMo 按静音拆分最多 30 秒片段；切分失败会回退为一次有界整文件请求并在结果中说明。MiMo 的词级时间是字符均匀估算的近似值；Groq Whisper 支持 language/prompt 并返回词级时间，MiMo 的 language/prompt 提示不生效；若后续片段失败，重试前先检查已有计费。结果时间戳相对媒体源，导入字幕轨前先计算时间偏移。先用 `audio.voice_catalog` 搜索静态音色快照，确认服务支持该 voice 后再调用 TTS；生成的音频可直接登记到工程素材，并保留脚本、服务 ID、模型、音色和生成选项，可随后由 `clip.add` 放进时间线。`image.generate` 支持 OpenFilm 常见画幅与分辨率、透明背景，以及引用图加 PNG mask/markup；引用素材只能从已登记的图像 asset ID 选择，生成图像会带 prompt/model 来源记录，可通过 `clip.add` 或合成图层使用。其他上传素材只通过已登记的 `asset_id` 显式选择，使用 multipart `files` 和 `form_fields`；不要传任意文件路径。每个 provider 请求只发送一次，不自动重试；MiMo ASR 会顺序请求各片段，发生后续片段错误时先检查服务用量再决定是否重跑。支持的图片、音频、视频响应会在探测后导入工程，其他二进制响应不会落地。
- `media.library_search` 和 `media.library_take` 针对 QiCut 随附 CC0 音效库。保留返回的来源与许可证 provenance。
- `media.thumbnail` 和 `media.waveform` 用于读取缩略图/波形；整段混音响度使用 `audio.loudness_analysis`，支持 EBU R128 integrated LUFS、LRA 和 true peak，不要把波形 RMS 当作响度。

## 预览和导出

- 单张海报用 `render.export_still`，指定 `at_us` 或默认序列中点；分镜 still set 用 `render.export_stills`，ZIP/编号图片可传最多 500 个 `at_us`，PDF/PPTX 最多 200 个，省略时自动取启用视频/叠加片段中点（上限 120）。用 `render.moments.suggest` 从场景、timeline markers 或每 1/2/3/5/10/15/30/60 秒生成候选；`render.moments.inspect/set` 跨会话读取或保存当前 project-sequence 的时间点，保存在本机 QiCut 用户设置，setter 经 expected revision 校验但不改项目历史。选择 PNG/JPG、ZIP/编号文件/PDF/PPTX、native/custom frame、contain/cover 与短边尺寸；PDF/PPTX 内部固定使用 JPEG 页面，PPTX speaker notes 写入时间戳。工具按帧率对齐并去重时点；输出均拒绝覆盖已有文件，文件组/文档先暂存再提交。Win32 Export 菜单可打开时间码多选器、加当前 playhead/胶片条游标帧、删除候选、异步查看帧、缩放和平移最多 12 个可见帧缩略图的胶片条、拖动选中的帧时点并保存选择；触控捏合、缩放滑块、按 OpenFilm 优先级逐帧懒加载以及真实素材视觉验收仍未实现。
- 先用 `preview.render_frame` 检查单帧；逐帧浏览时使用 `preview.step_frame`，按序列帧率步进。
- 调色分析使用 `color.scopes.inspect`，默认返回选定序列帧经共享 grade/overlay/caption 管线渲染后的数值 RGB/luma 直方图、波形、RGB Parade、BT.709 vectorscope 和 IRE/白平衡等读数；传入 `clip_id` 可只分析该片段及自身动画/效果。该工具只读，不修改工程。桌面 Color Scopes 也提供 CLIP/SEQ 目标切换。
- 导出用 `render.start` 固定 revision，轮询 `render.get` 直至完成/失败/取消。MCP 重启后先用 `render.list` 查找中断任务，再用 `render.resume` 从固定工程快照重新开始。报告实际的百分比、状态、输出路径和错误。
- `render.cancel` 只取消对应活动 job。默认导出为 H.264/AAC MP4；`h265` 需要 `libx265`，`vp9` 需要 `libvpx-vp9` 并输出 WebM/Opus，ProRes 422 HQ/4444 需要 `prores_ks` 并输出 MOV/PCM；`png` 输出静音的逐帧 PNG ZIP（`.zip`，可选 alpha，最多 108000 帧 / 32 GiB），不接受质量、码率或响度设置。设置 `alpha: true` 时，H.264 输出 QTRLE/ARGB MOV，VP9 输出 yuva420p WebM，ProRes 4444 输出透明 ProRes MOV。导出需要本机 FFmpeg；字幕渲染还需要支持 libass subtitles filter 的构建。
- 重复交付时先用 `render.preset.list` 查找项目预设；没有合适配置时用 `render.preset.create`，需要更改时 `render.preset.update`，移除时 `render.preset.delete`。用 `render.start_preset` 启动时，预设渲染选项按原值使用，序列、输出名、revision 和覆盖策略仍由任务提供。预设改变或删除不会改变已经启动的任务。
- 多版本交付时用 `render.batch.start` 一次提交 1–20 个预设输出；先确认每个输出名、扩展名与 overwrite 策略，并确保同一批次路径唯一。批次整体验证通过后才会入队，最多两个任务同时渲染。轮询 `render.batch.get` 获取聚合和单项状态；`render.batch.cancel` 停止排队/运行中的剩余任务。失败或重启中断的子任务可分别用 `render.resume` 重试。
- 可设置 `four_k: true` 输出 3840 像素宽的画面，或用 `scale` 指定 0.1–8 的比例；显式 `scale` 优先于 4K 默认值。缩放不会改项目序列尺寸。
- `render.export` 与 `render.start` 可通过 `from_us` 和 `to_us` 一起导出 `[from_us, to_us)` 时间范围，单位为整数微秒；必须满足 `0 <= from_us < to_us <=` 序列时长。结果中的 `start_us` 是原时间线起点，`duration_us` 是输出长度。
- `motion_blur: true` 默认使用 8 个居中时间采样和 0.5 帧 shutter；可传 `samples`（1–64）与 `shutter`（0–1 帧）。CLI 对应 `--blur`、`--samples`、`--shutter`。结果返回实际 `motion_blur_samples` 与 `shutter`；`samples: 1` 或 `shutter: 0` 不做时间累积。
- 所有视频导出均经过 OpenFilm 的 48 kHz gain bus 与 12-tap true-peak lookahead limiter。先调用 `audio.loudness_analysis` 读取完整序列或时间区间的混音响度；需要目标响度时可将 `loudness_lufs` 设为 -70..-5 LUFS，CLI 使用 `--loudness-lufs`。目标导出按源混音测量调节 gain，并在 AAC 编码后最多校正三轮。结果返回归一化前后测量与 `within_target`；报告目标未达成时不要声称成片满足响度规格。
- `render.resume` 会从头重新执行 FFmpeg 导出，不会从某一帧续跑。当前导出支持能力以 `engine.capabilities` 为准，不要承诺未实现的效果。


- Groq TTS 使用 service.list 返回的 https://api.groq.com 服务与 Bearer 凭据。先用 audio.voice_catalog 按 groq 及模型筛选 Orpheus 音色；每段不超过 200 个字符，只能请求 WAV。Canvas 语音 brief 也能选择 `provider: groq`，但必须移除 notes/style/markup，并使用 voice_catalog 返回的模型匹配 voice。
