# 阅读译文与原站内容映射修复

目标：按用户补充优先修复本地题源，解析注入后译文逐段紧随对应原文，同时核验原站解析映射，保持做题/复盘行为。

- [x] 定位返回数据、段落标识、注入与展示链路，检查真实样本。
- [x] 修复映射/展示并补充有意义的行为回归。
- [x] 定向验证后依次执行 static suite、practice flow，检查改动。

边界：Tauri + Vue + Rust；远端材料按需获取，不扩展永久缓存。保留工作区其他会话的规划改动。

错误记录：PowerShell 下 rg 显式通配路径无效，改目录+glob；Python 无 bs4，改标准库 HTMLParser；部分题源为 bodyHtml 而非 html，扫描同时读取两者。

验证环境记录：普通 Vite allow-list 不允许 e2e fixture，使用 developer/tests/e2e 独立 config；测试直接引入 vue 文件导致双 runtime，改独立 JS 模块通过 Vite 解析 vue；Vite 重写目录 URL 丢尾斜线，测试路径规范化补齐。p1-medium-249 仅题目解析无全文译文，不作为九条译文样本。
