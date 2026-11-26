# QiCut Media and Render Skill

## 素材

- 用 `media.probe` 检查媒体；`media.import` 将本机文件复制到工程并登记资产；`asset.relink` 为已有资产 ID 接回替代文件。
- 原生素材栏也可选中资产并使用 Relink Selected Asset；替换文件必须与原资产保持相同媒体类别，UI 会异步探测并保留稳定资产 ID。
- `media.search_local` 仅搜索用户指定的本机目录，结果应交给 `media.import`；它拒绝网络共享路径并限制遍历范围。
- `media.library_search` 和 `media.library_take` 针对 QiCut 随附 CC0 音效库。保留返回的来源与许可证 provenance。
- `media.thumbnail` 和 `media.waveform` 用于读取缩略图/波形，不要据此声称完成了人物识别、转录或响度分析。

## 预览和导出

- 先用 `preview.render_frame` 检查单帧；逐帧浏览时使用 `preview.step_frame`，按序列帧率步进。
- 导出用 `render.start` 固定 revision，轮询 `render.get` 直至完成/失败/取消。报告实际的百分比、状态、输出路径和错误。
- `render.cancel` 只取消对应活动 job。默认导出为 H.264/AAC MP4；需要透明通道时设置 `alpha: true` 并使用 `.mov`，输出为 lossless QTRLE/ARGB，同时保留 AAC。导出需要本机 FFmpeg；字幕渲染还需要支持 libass subtitles filter 的构建。
- 可设置 `four_k: true` 输出 3840 像素宽的画面，或用 `scale` 指定 0.1–8 的比例；显式 `scale` 优先于 4K 默认值。缩放不会改项目序列尺寸。
- `render.export` 与 `render.start` 可通过 `from_us` 和 `to_us` 一起导出 `[from_us, to_us)` 时间范围，单位为整数微秒；必须满足 `0 <= from_us < to_us <=` 序列时长。结果中的 `start_us` 是原时间线起点，`duration_us` 是输出长度。
- `motion_blur: true` 默认使用 8 个居中时间采样和 0.5 帧 shutter；可传 `samples`（1–64）与 `shutter`（0–1 帧）。CLI 对应 `--blur`、`--samples`、`--shutter`。结果返回实际 `motion_blur_samples` 与 `shutter`；`samples: 1` 或 `shutter: 0` 不做时间累积。
- 当前导出支持能力以 `engine.capabilities` 为准；批量预设和跨重启恢复尚未实现，不要承诺未实现的效果。
