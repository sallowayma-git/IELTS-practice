# 发现

- 初始工作区产品源码无改动，其他会话的 .planning 文件已有改动。
- ReadingPassagePane 当前把 material.parts 的逐句译文与 officialPassageExplanations 都放在全文节点之后，需继续核实数据来源和 ID。
- 阅读 README 与既有九分体验审查记录：远端材料按需获取，SQLite 保存用户作答/成绩，不能以全量永久缓存解决本问题。
- 用户强调本地题源：本地直接根因是 article 后 officialPassageNotes 独立列表。1617 条现有 note 均仅 label/text，export 未丢字段；前端 normalization 不保留将来可能带入的 ID。
- 真实资源结构：p1-low-61 为说明+9个无标签正文 p，译文 A–I；p1-high-01 为带答题控件 paragraph-wrapper A–H；p1-high-110 为 para-A 等 DOM ID；p3-medium-169 每个 wrapper 含多个 p；p1-low-69 有 E-F/G-H 合并译文。
- 不能按数组 zip：部分资料译文段数明显少于正文，p1-high-171 存在 5-6 与 6 重叠，p1-low-84 为语义标签。无法确认的映射应保留并单独提示。
- 原站解析请求使用内部题 ID 携带 part/group 参数，返回乱序不改变映射；前端 getGroupOfficialExplanations 只按显示题号归组，有跨 Part 重号串组风险。
- 独立复核已修复两项：blockId 必须在所有匹配路径优先限制候选；先高亮整段会把 strong 标签包进 span，识别通过 Range 检查段首文本保持高亮节点。
- 全量224份有段落译文的资源：192份全部定位，32份存在未确认项；1617条中1446条已映射、171条保留在明确提示的未匹配区。不能把这些旧资料标签异常说成已重新校正译文内容。
- 所有224份资源的题目解析按新旧规则逐组比对集合无差异（独立复核），多Part同题号则由新ID规则隔离。
- bodyHtml 是实际存在的旧本地正文格式，原组件仅读html；现兼容两者，实际 p1-high-194 8段通过组件回归。
