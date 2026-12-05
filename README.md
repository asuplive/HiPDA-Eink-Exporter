# HiPDA-Eink Windows 版 v1.0.0（Rust）

面向墨水屏的论坛离线阅读工具：抓取 4d4y 论坛（Discuz 7.2）内容，生成 EPUB 3 文件，并在局域网内分享给墨水屏设备下载。功能对齐 Android 版 HiPDA-Eink v1.5.5。

- 程序：`hipda-eink.exe`（Windows x64 单文件，无需安装运行时）
- 源码工程：`D:\eink-rs\HiPDA-Eink-Rust`（13 个模块，约 5700 行）
- 构建工具链：Rust stable GNU（`stable-x86_64-pc-windows-gnu`）

## 一、运行方式

### 1. 交互菜单

```
hipda-eink.exe
```

菜单覆盖：登录、选择来源、选择板块、参数设置、导出、查看产出、局域网分享、退出。

### 2. 命令行

```
hipda-eink.exe --help
```

| 参数 | 说明 |
| --- | --- |
| `--login --user 账号` | 运行时提示输入密码；也可用 `--pass` 或环境变量 `HUSER` / `HPASS`，密码不落盘 |
| `--boards` | 列出板块 |
| `--selftest [--no-network]` | 自测并写出报告 |
| `--export` | 抓取并导出 EPUB |
| `--records` | 列出产出文件 |
| `--share [--file 路径]` | 局域网分享 |
| `--source <来源>` | `board_all` / `board_digest` / `favorites` / `today_new` / `today_replied` / `reply_ranking` / `thread_ids` |
| `--board <fid>` | 板块，多选用逗号 |
| `--threads <tid>` | 指定主题，配合 `--source thread_ids` |
| `--output <目录>` | 输出目录 |
| `--name <书名>` | EPUB 文件名（不含扩展名） |
| `--concurrency N` / `--max-threads N` / `--max-pages N` | 并发数 / 主题上限 / 单主题页数上限 |
| `--no-images` / `--no-avatars` | 不导出正文图片 / 头像 |
| `--port N` / `--hold 秒` | 分享端口 / 保持时长 |
| `--version` / `--help` | 版本 / 帮助 |

支持 `--key value` 与 `--key=value` 两种写法；拼错的参数会直接报“无法识别的参数”。

### 3. 常用示例

```bat
:: 登录（密码运行时输入）
hipda-eink.exe --login --user 你的账号

:: 导出安卓板块精华
hipda-eink.exe --source board_digest --board 60 --max-threads 3 --name 安卓精粹 --export

:: 按主题号导出到指定目录
hipda-eink.exe --source thread_ids --threads 448060,448061 --name 收藏 --output D:\books --export

:: 局域网分享，墨水屏浏览器下载
hipda-eink.exe --share --file D:\books\收藏.epub --port 8080
```

## 二、功能

- 七种抓取来源：板块全部、板块精华、我的收藏、今日新帖、今日我回复过的、回帖排行、指定主题号
- 登录：`logging.php` 表单登录，Cookie 以 `cdb_auth` 判定；凭据仅运行时使用，不落盘、不进日志
- EPUB 3 排版：白底黑字、直线条、墨水屏友好（行高 1.62、正文缩进 2em、2px 黑色分隔线、1px 圆角图片框）
- 内容：楼层、作者、发表时间、引用、签名、正文图片、头像、封面、目录
- 图片：多线程并发 + 限流；失败处写 `[图片未下载：原因]` 占位，关闭图片时为 `[图片未导出]`
- 进度：逐条耗时、楼层/图片计数、总体预计剩余时间
- 产出记录：最多 60 条，按路径去重；文件已不存在时自动清理无效记录
- 局域网分享：`http://<本机IP>:<端口>/<token>/`，支持 HEAD、Range 断点续传、中文文件名

## 三、数据位置

| 内容 | 路径 |
| --- | --- |
| 设置 / 产出记录 / Cookie 缓存 | `%APPDATA%\HiPDA-Eink\` |
| 默认输出目录 | `%USERPROFILE%\Documents\HiPDA-Eink\` |
| 自测报告 | `%USERPROFILE%\Documents\HiPDA-Eink\自测报告.md` |

## 四、验收结果（v1.0.0 最终构建）

| 项目 | 结果 |
| --- | --- |
| 离线自测 | 49 项，通过 49，失败 0 |
| 联网自测 | 49 项，通过 49，失败 0（站点登录页 HTTP 200，formhash 存在） |
| 发布验收导出 | 安卓板块精华：2 主题 / 200 层 / 52 图 / 4.5 MB / 21 秒 |
| EPUBCheck 5.1.0 | 0 fatals / 0 errors / 0 warnings / 0 infos |
| 局域网分享 | 列表 200、文件 HEAD 200、Range 206、错误 token 与错误序号 404、下载文件 SHA256 与源一致 |
| 错误提示 | 未登录来源、未选板块、非法端口、未知参数、错误密码、主题号不存在均有中文明确提示 |

## 五、已知限制

- 站点需要桌面浏览器 UA；登录态失效时，收藏类来源会提示重新登录。
- 主题号不存在（如 448061 返回 HTTP 404）时该主题被跳过，不生成空章节，导出末尾汇总“失败主题”；全部失败时提示“没有任何主题抓取成功，未生成 EPUB”并返回非 0 退出码。
- 本机 MSVC 缺 `link.exe`，只能用 GNU 工具链构建：

```
set PATH=C:\msys64\mingw64\bin;%PATH%
set RUSTUP_TOOLCHAIN=stable-x86_64-pc-windows-gnu
cargo build --release
```
*（内容由AI生成，仅供参考）*
