# QiCut Review Skill

## 收集反馈

读取 `review.inspect` 和 `desktop.selection_context`。每条批注记录一个序列时间点或半开时间区间，可选归一化画面矩形、作者、正文、resolved 状态及有序回复。桌面 context 的 `fresh` 必须为 true 才能当作当前播放头/选择使用。

## 标记与处理

- 使用 `review.annotation.set` 新建或替换批注，时间仍使用整数微秒；区域使用相对画面 `0..1` 的坐标。
- 用 `review.annotation.delete` 删除指定批注。完成修改后重新调用 `review.inspect` 确认状态。
- 用 `review.reply.set` 在指定批注下创建或更新回复；用 `review.reply.delete` 删除回复。回复始终属于原批注，并通过相同 revision/undo 事务保存。
- 将批注当作剪辑建议和定位信息；除非用户授权且工程证据清楚，不要把一句反馈自动扩展为无关的剪辑改动。
- 原生 Review 工作区可滚动浏览完整线程、选中并编辑/删除回复或添加回复；MCP 可读取和维护完整回复列表。实时协作和多人在线状态仍不提供。

## 回看

用 `preview.step_frame` 和 `preview.render_frame` 回到标注附近检查画面；修改后再次渲染相关时间点，并报告是否已解决。
