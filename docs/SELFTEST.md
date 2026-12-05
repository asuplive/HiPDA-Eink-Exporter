# 全面自测报告

- 时间：2026-12-02 01:19:10
- 用例：46 项 · 通过 46 · 失败 0
- 耗时：9 秒

| # | 用例 | 结果 | 详情 |
|---|---|---|---|
| 1 | 输出目录可写 | 通过 | D:\eink-rs\HiPDA-Eink-Rust\output |
| 2 | 配置目录可用 | 通过 | C:\Users\Administrator\AppData\Roaming\HiPDA-Eink |
| 3 | 设置读写 | 通过 | 站点 https://www.4d4y.com/forum，并发 8，端口 8080 |
| 4 | 产出记录读写 | 通过 | 已记录 0 条 |
| 5 | extract_tid | 通过 | 3 组用例全部匹配 |
| 6 | 正文图片候选 URL | 通过 | 生成 3 个候选：https://www.4d4y.com/forum/attachments/month_2612/a.jpg ／ https://www.4d4y.com/attachments/month_2612/a.jpg ／ http://www.4d4y.com/forum/attachments/month_2612/a.jpg |
| 7 | attachment.php 候选互换 | 通过 | 3 个候选 |
| 8 | 头像优先小尺寸 | 通过 | 首选 https://www.4d4y.com/forum/uc_server/data/avatar/000/00/00/12_avatar_small.jpg |
| 9 | 文件名清洗 | 通过 | → 测试 标题 含 非法 字符 引号 |
| 10 | 超长标题截断 | 通过 | 80 字 |
| 11 | 板块列表解析 | 通过 | 3 个板块：Geek Talks(2)、E-INK(6)、Lifestyle(14) |
| 12 | 主题列表解析 | 通过 | 3 个主题，首条 tid=9001 回复=128，页码 3 |
| 13 | 回复数/最后回复解析 | 通过 | 回复 128 · 最后回复 2026-12-01 21:10 |
| 14 | 图片夹在文中不丢 | 通过 | 图 1 张，输出：<p class="tx">甲段</p>
<p class="tx">乙段</p>
<p class="tx img-p"><img src="%IMG0%" alt="图"/></p>
<p class="tx">[微笑]</p>
 |
| 15 | 楼层解析 | 通过 | 2 层，标题「大家用什么阅读器看 PDF - E-INK - 4D4Y」 |
| 16 | 正文图片抽取（表情剔除） | 通过 | 1 楼 1 张，2 楼 1 张 |
| 17 | 引用与签名解析 | 通过 | 引用：bob 发表于 2026-12-01 10:00先用的是 Kindle · 签名：签名：只用墨水屏 |
| 18 | 头像解析 | 通过 | https://www.4d4y.com/forum/uc_server/data/avatar/000/00/00/12_avatar_small.jpg |
| 19 | 分页页数解析 | 通过 | 最大页 2 |
| 20 | 正文段落结构 | 通过 | 正文 221 字节，p.tx=true，%IMG0%=true，片段：<p class="tx">先用的是 Kindle，pdf 体验一般。</p>
<p class="tx">后来换了 10 寸的，看扫描版舒服多了。</p>
<p class="tx img-p"><img src="%IMG0%" alt="设备照片"/></p>
<p class="tx">[微笑]</p>
 |
| 21 | 章节渲染不含占位符 | 通过 | 1189 字节 |
| 22 | 楼层卡片与行内头像 | 通过 | 含 post / av / floor / author-info 结构 |
| 23 | 图片路径相对化 | 通过 | <img> 共 4 处，片段：<h1 class="thread-title">大家用什么阅读器看 PDF</h1>
<div class="thread-head"><p class="toc-line">板块：E-INK · 楼层：2 · 页数：2</p></div>
<div class="post">
<p class="post-head"><img class="av" src="../images/av_0002.jpg" alt=""/><span … |
| 24 | 图片失败占位 | 通过 | 失败图片写入原因占位 |
| 25 | 图片格式识别 | 通过 | 6 组魔数/类型用例全部正确 |
| 26 | 体积阈值常量 | 通过 | 最小 128 字节，最大 12582912 字节 |
| 27 | EPUB 写入 | 通过 | 6156 字节 → C:\Users\Administrator\AppData\Roaming\HiPDA-Eink\temp\自测样张.epub |
| 28 | EPUB 结构校验 | 通过 | EPUB 结构合法（mimetype 首位且未压缩） |
| 29 | 墨水屏样式规则 | 通过 | 6 条关键规则齐全（样式 v4.0） |
| 30 | 章节 XHTML 合法 | 通过 | 1593 字节 |
| 31 | 图片条目落盘 | 通过 | 4 个图片条目 |
| 32 | OPF 清单与 spine | 通过 | manifest 与 spine 引用完整 |
| 33 | NCX 目录 | 通过 | 738 字节 |
| 34 | 局域网服务启动 | 通过 | http://192.168.1.4:18080/98979/（端口 18080，口令 98979） |
| 35 | 根路径跳转 | 通过 | HTTP 302 |
| 36 | 文件列表页 | 通过 | HTTP 200 |
| 37 | 错误口令拒绝 | 通过 | HTTP 404 |
| 38 | HEAD 请求 | 通过 | HTTP 200，响应体 0 字节，Content-Length 头 无 |
| 39 | 完整下载 | 通过 | HTTP 200，6156 / 6156 字节 |
| 40 | Range 断点续传 | 通过 | HTTP 206，100 字节 |
| 41 | 中文文件名下载头 | 通过 | attachment; filename="____.epub"; filename*=UTF-8''%E8%87%AA%E6%B5%8B%E6%A0%B7%E5%BC%A0%2Eepub |
| 42 | 服务停止 | 通过 | 关闭后端口不再响应 |
| 43 | GBK 解码 | 通过 | → 中文 |
| 44 | UTF-8 解码 | 通过 | → 中文测试 |
| 45 | 无声明编码回退 | 通过 | → 没有声明编码 |
| 46 | 站点登录页可达 | 通过 | HTTP 200，11131 字节，formhash 存在 |

## 备注

- 程序版本 v1.0.0
