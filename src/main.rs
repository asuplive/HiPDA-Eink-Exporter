//! HiPDA-Eink Windows 版：Discuz 论坛抓取 → 墨水屏 EPUB 导出 → 局域网分享。
//! 无参数运行为交互菜单；带参数运行为命令行模式。

mod epub;
mod export;
mod fetch;
mod fixtures;
mod http;
mod images;
mod lan;
mod model;
mod parse;
mod progress;
mod selftest;
mod store;

use std::io::{self, Write};
use std::path::{Path, PathBuf};

use anyhow::{bail, Result};

use model::{Board, Settings, SourceKind};

const APP_NAME: &str = "墨水屏论坛下载器 · Windows 版";
const VERSION: &str = env!("CARGO_PKG_VERSION");

/// 控制台统一用 UTF-8 代码页，避免中文在 cmd / 重定向时乱码。
#[cfg(windows)]
fn setup_console() {
    #[link(name = "kernel32")]
    extern "system" {
        fn SetConsoleOutputCP(cp: u32) -> i32;
        fn SetConsoleCP(cp: u32) -> i32;
    }
    const UTF8_CP: u32 = 65001;
    unsafe {
        SetConsoleOutputCP(UTF8_CP);
        SetConsoleCP(UTF8_CP);
    }
}

#[cfg(not(windows))]
fn setup_console() {}

fn main() {
    setup_console();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = if args.is_empty() {
        interactive()
    } else {
        cli(&args)
    };
    match result {
        Ok(()) => {}
        Err(e) => {
            eprintln!("\n出错了：{}", e);
            if args.is_empty() {
                pause();
            }
            std::process::exit(1);
        }
    }
}

// ---------------------------------------------------------------- 交互模式

fn interactive() -> Result<()> {
    let mut settings = store::load_settings();
    let mut fetcher = build_fetcher(&settings);
    let mut boards: Vec<Board> = vec![];
    let mut logged_user = String::new();

    println!("======================================");
    println!(" {} v{}", APP_NAME, VERSION);
    println!("======================================");
    if settings.use_saved_cookie {
        if let Some(dump) = store::load_cookie_dump() {
            fetcher.http.cookie_load(&dump);
            if fetcher.is_logged_in() {
                logged_user = settings.username.clone();
                if logged_user.is_empty() {
                    logged_user = "已保存的登录状态".to_string();
                }
            }
        }
    }

    loop {
        println!("\n--------------------------------------");
        println!(" 站点：{}", settings.site);
        println!(
            " 登录：{}",
            if logged_user.is_empty() {
                "未登录（收藏/今日回复等功能需要登录）".to_string()
            } else {
                format!("{}（已登录）", logged_user)
            }
        );
        println!(
            " 来源：{}　板块：{}　上限：{} 个主题 / {} 页",
            settings.source.label(),
            if settings.board_ids.is_empty() {
                "未选择".to_string()
            } else {
                settings
                    .board_ids
                    .iter()
                    .map(|id| board_name_of(&boards, *id))
                    .collect::<Vec<_>>()
                    .join("、")
            },
            settings.max_threads,
            settings.max_pages_per_thread
        );
        println!(
            " 输出：{}　图片：{}　头像：{}　作者详情：{}　并发：{}　端口：{}",
            settings.output_dir,
            if settings.include_images { "含" } else { "不含" },
            if settings.include_avatars { "含" } else { "不含" },
            if settings.include_author_detail {
                "含"
            } else {
                "不含"
            },
            settings.concurrency,
            settings.lan_port
        );
        println!("--------------------------------------");
        println!(" 1) 登录账号");
        println!(" 2) 选择抓取来源");
        println!(" 3) 选择板块");
        println!(" 4) 修改设置");
        println!(" 5) 开始抓取并导出 EPUB");
        println!(" 6) 局域网分享（同 WiFi 传到墨水屏）");
        println!(" 7) 产出文件（打开 / 删除 / 分享）");
        println!(" 8) 全面自测");
        println!(" 0) 退出");
        let choice = read_line("请选择 [0-8]: ");
        match choice.as_str() {
            "1" => {
                if login_flow(&mut settings, &mut fetcher).is_ok() {
                    logged_user = settings.username.clone();
                    boards = fetcher.boards().unwrap_or_default();
                    let _ = store::save_settings(&settings);
                }
            }
            "2" => pick_source(&mut settings),
            "3" => {
                if boards.is_empty() {
                    println!("正在取板块列表…");
                    boards = fetcher.boards().unwrap_or_default();
                }
                if boards.is_empty() {
                    println!("板块列表为空，请先检查网络或登录。");
                } else {
                    pick_boards(&mut settings, &boards);
                }
            }
            "4" => edit_settings(&mut settings, &mut fetcher),
            "5" => {
                if let Err(e) = run_export(&mut settings, &mut fetcher, &mut boards) {
                    println!("导出失败：{}", e);
                }
            }
            "6" => share_flow(&settings)?,
            "7" => records_flow(&settings)?,
            "8" => {
                if let Err(e) = selftest_flow(&settings, true) {
                    println!("自测失败：{}", e);
                }
            }
            "0" => {
                println!("已退出。");
                return Ok(());
            }
            _ => println!("请输入 0-8 之间的数字。"),
        }
    }
}

fn build_fetcher(settings: &Settings) -> fetch::Fetcher {
    fetch::Fetcher::new(&settings.site)
}

fn board_name_of(boards: &[Board], id: u32) -> String {
    boards
        .iter()
        .find(|b| b.id == id)
        .map(|b| format!("{}({})", b.name, b.id))
        .unwrap_or_else(|| id.to_string())
}

fn login_flow(settings: &mut Settings, fetcher: &mut fetch::Fetcher) -> Result<()> {
    println!("\n账号密码只在本次运行中使用，不写入源码、设置文件与日志。");
    let user = ask("用户名", &settings.username);
    if user.is_empty() {
        println!("用户名不能为空。");
        return Ok(());
    }
    let pass = read_line("密码（输入不回显由终端决定，回车确认）: ");
    if pass.is_empty() {
        println!("密码不能为空。");
        return Ok(());
    }
    println!("正在登录…");
    let outcome = fetcher.login(&user, &pass)?;
    println!("{}", outcome.message);
    if outcome.success {
        settings.username = user;
        settings.use_saved_cookie = true;
        let _ = store::save_cookie_dump(&fetcher.http.cookie_dump());
        let _ = store::save_settings(settings);
        println!("登录状态已保存（仅 Cookie，不含密码）。");
    }
    Ok(())
}

fn pick_source(settings: &mut Settings) {
    println!("\n可选来源：");
    let all = SourceKind::all();
    for (i, s) in all.iter().enumerate() {
        println!(
            " {}) {} —— {}{}",
            i + 1,
            s.label(),
            s.key(),
            if s.needs_login() { "（需要登录）" } else { "" }
        );
    }
    let input = read_line("输入序号（回车保持不变）: ");
    if input.is_empty() {
        return;
    }
    if let Ok(n) = input.parse::<usize>() {
        if n >= 1 && n <= all.len() {
            settings.source = all[n - 1];
            let _ = store::save_settings(settings);
            println!("已选择：{}", settings.source.label());
        }
    }
}

fn pick_boards(settings: &mut Settings, boards: &[Board]) {
    println!("\n板块列表：");
    for (i, b) in boards.iter().enumerate() {
        println!(" {:>2}) {:<18} fid={}", i + 1, b.name, b.id);
    }
    println!(" 提示：输入序号或 fid，多个用逗号分隔；直接回车保持不变。");
    let input = read_line("选择板块: ");
    if input.is_empty() {
        return;
    }
    let mut ids: Vec<u32> = vec![];
    for part in input.split(',') {
        let key = part.trim();
        if key.is_empty() {
            continue;
        }
        if let Ok(idx) = key.parse::<usize>() {
            if idx >= 1 && idx <= boards.len() {
                ids.push(boards[idx - 1].id);
                continue;
            }
        }
        if let Ok(fid) = key.parse::<u32>() {
            if boards.iter().any(|b| b.id == fid) {
                ids.push(fid);
            }
        }
    }
    ids.sort_unstable();
    ids.dedup();
    if ids.is_empty() {
        println!("没有识别到有效板块。");
    } else {
        settings.board_ids = ids;
        let _ = store::save_settings(settings);
        println!("已选择 {} 个板块。", settings.board_ids.len());
    }
}

fn edit_settings(settings: &mut Settings, fetcher: &mut fetch::Fetcher) {
    loop {
        println!("\n--- 修改设置 ---");
        println!(" 1) 输出目录：{}", settings.output_dir);
        println!(" 2) 站点地址：{}", settings.site);
        println!(" 3) 主题数量上限：{}", settings.max_threads);
        println!(" 4) 单主题页数上限：{}", settings.max_pages_per_thread);
        println!(" 5) 并发数：{}", settings.concurrency);
        println!(
            " 6) 导出正文图片：{}",
            if settings.include_images { "开启" } else { "关闭" }
        );
        println!(
            " 7) 导出头像：{}",
            if settings.include_avatars { "开启" } else { "关闭" }
        );
        println!(" 8) 分享端口：{}", settings.lan_port);
        println!(" 9) 指定主题 tid（当前：{}）", if settings.thread_ids.is_empty() {
            "无".to_string()
        } else {
            settings
                .thread_ids
                .iter()
                .map(|t| t.to_string())
                .collect::<Vec<_>>()
                .join(",")
        });
        println!(
            " 10) 导出作者详细信息：{}",
            if settings.include_author_detail {
                "开启"
            } else {
                "关闭"
            }
        );
        println!(" 0) 返回");
        let c = read_line("请选择: ");
        match c.as_str() {
            "1" => {
                let v = ask("新的输出目录", &settings.output_dir);
                if !v.is_empty() {
                    if std::fs::create_dir_all(&v).is_ok() {
                        settings.output_dir = v;
                        println!("目录已生效。");
                    } else {
                        println!("目录无法创建，请换一个路径。");
                    }
                }
            }
            "2" => {
                let v = ask("新的站点地址", &settings.site);
                if !v.is_empty() {
                    settings.site = http::normalize_base(&v);
                    *fetcher = build_fetcher(settings);
                    println!("站点已切换：{}", settings.site);
                }
            }
            "3" => {
                let v = ask("主题数量上限（1-500）", &settings.max_threads.to_string());
                if let Ok(n) = v.parse::<usize>() {
                    settings.max_threads = n.clamp(1, 500);
                    println!("已设为 {}", settings.max_threads);
                }
            }
            "4" => {
                let v = ask(
                    "单主题抓取页数上限（1-40）",
                    &settings.max_pages_per_thread.to_string(),
                );
                if let Ok(n) = v.parse::<usize>() {
                    settings.max_pages_per_thread = n.clamp(1, 40);
                    println!("已设为 {}", settings.max_pages_per_thread);
                }
            }
            "5" => {
                let v = ask("并发数（1-16）", &settings.concurrency.to_string());
                if let Ok(n) = v.parse::<usize>() {
                    settings.concurrency = n.clamp(1, 16);
                    println!("已设为 {}", settings.concurrency);
                }
            }
            "6" => {
                settings.include_images = !settings.include_images;
                println!(
                    "正文图片：{}",
                    if settings.include_images { "开启" } else { "关闭" }
                );
            }
            "7" => {
                settings.include_avatars = !settings.include_avatars;
                println!(
                    "头像：{}",
                    if settings.include_avatars { "开启" } else { "关闭" }
                );
            }
            "8" => {
                let v = ask("分享端口（8080-8099）", &settings.lan_port.to_string());
                if let Ok(n) = v.parse::<u16>() {
                    settings.lan_port = n.clamp(8080, 8099);
                    println!("已设为 {}", settings.lan_port);
                }
            }
            "9" => {
                let v = read_line("输入 tid，多个用逗号分隔（回车清空）: ");
                settings.thread_ids = v
                    .split(',')
                    .filter_map(|s| s.trim().parse::<u32>().ok())
                    .collect();
                if !settings.thread_ids.is_empty() {
                    settings.source = SourceKind::ThreadIds;
                }
                println!("已记录 {} 个 tid。", settings.thread_ids.len());
            }
            "10" => {
                settings.include_author_detail = !settings.include_author_detail;
                println!(
                    "作者详细信息：{}",
                    if settings.include_author_detail {
                        "开启"
                    } else {
                        "关闭"
                    }
                );
            }
            "0" => {
                let _ = store::save_settings(settings);
                return;
            }
            _ => {}
        }
        let _ = store::save_settings(settings);
    }
}

fn run_export(
    settings: &mut Settings,
    fetcher: &mut fetch::Fetcher,
    boards: &mut Vec<Board>,
) -> Result<()> {
    if settings.source.needs_login() && !fetcher.is_logged_in() {
        println!("当前来源需要登录，请先执行 1) 登录账号。");
        return Ok(());
    }
    if settings.source.needs_board() && settings.board_ids.is_empty() {
        println!("当前来源需要选择板块，请先执行 3) 选择板块。");
        return Ok(());
    }
    if settings.source == SourceKind::ThreadIds && settings.thread_ids.is_empty() {
        println!("当前来源为指定主题，请先在设置里填写 tid。");
        return Ok(());
    }
    if boards.is_empty() {
        println!("正在取板块列表…");
        *boards = fetcher.boards().unwrap_or_default();
    }
    println!("\n正在收集待抓取主题…");
    let targets = fetcher.collect_targets(
        settings.source,
        &settings.board_ids,
        &settings.thread_ids,
        settings.max_threads,
        boards,
    )?;
    if targets.is_empty() {
        println!("没有收集到主题，请检查来源、板块或登录状态。");
        return Ok(());
    }
    println!(
        "共 {} 个主题待抓取（来源：{}，单主题最多 {} 页）",
        targets.len(),
        settings.source.label(),
        settings.max_pages_per_thread
    );
    let default_name = epub::default_book_title(settings.source.label());
    let name = ask("EPUB 文件名（不含扩展名）", &default_name);

    let opts = export::ExportOptions {
        output_dir: PathBuf::from(&settings.output_dir),
        file_name: name,
        include_images: settings.include_images,
        include_avatars: settings.include_avatars,
        include_author_detail: settings.include_author_detail,
        concurrency: settings.concurrency,
        max_pages_per_thread: settings.max_pages_per_thread as u32,
    };
    let outcome = export::export(
        fetcher,
        &targets,
        settings.source.label(),
        &http::host_of(&settings.site),
        &opts,
    )?;

    println!("\n================ 完成 ================");
    println!(" 文件：{}", outcome.epub.path);
    println!(" 体积：{}", store::human_size(outcome.epub.size_bytes));
    println!(
        " 内容：{} 个主题 / {} 个楼层 / {} 张图片",
        outcome.threads_done, outcome.posts, outcome.images_ok
    );
    println!(
        " 图片失败 {} 张，主题失败 {} 个",
        outcome.images_failed,
        outcome.threads_failed.len()
    );
    println!(" 耗时：{}", store::format_duration(outcome.seconds));
    if let Ok(check) = epub::verify_epub(Path::new(&outcome.epub.path)) {
        println!(
            " 结构自检：{}（{} 个条目）",
            if check.ok { "通过" } else { "异常" },
            check.entry_count
        );
        if !check.ok {
            println!(" 详情：{}", check.message);
        }
    }
    if !outcome.threads_failed.is_empty() {
        println!(" 失败主题：");
        for (tid, title, err) in outcome.threads_failed.iter().take(10) {
            println!("  - {}（{}）：{}", progress::truncate(title, 30), tid, err);
        }
    }
    println!("======================================");
    Ok(())
}

fn share_flow(settings: &Settings) -> Result<()> {
    let records = store::load_records();
    if records.is_empty() {
        println!("还没有产出文件，请先导出一次。");
        return Ok(());
    }
    let files: Vec<PathBuf> = records
        .iter()
        .map(|r| PathBuf::from(&r.path))
        .filter(|p| p.exists())
        .collect();
    if files.is_empty() {
        println!("产出记录里的文件都已不存在。");
        return Ok(());
    }
    let share = lan::start(files.clone(), settings.lan_port)?;
    println!("\n局域网分享已开启：");
    println!(" 访问地址：{}", share.url);
    println!(" 文件数量：{}", share.file_count);
    println!(" 在墨水屏的浏览器里输入上面的地址即可下载。");
    println!(" 按回车停止分享…");
    let _ = read_line("");
    share.stop();
    println!("分享已停止。");
    Ok(())
}

fn records_flow(settings: &Settings) -> Result<()> {
    let records = store::load_records();
    if records.is_empty() {
        println!("还没有产出文件。");
        return Ok(());
    }
    println!("\n--- 产出文件 ---");
    for (i, r) in records.iter().enumerate() {
        println!(
            " {:>2}) {}　{}　{}　{}",
            i + 1,
            r.name,
            store::human_size(r.size_bytes),
            format_ts(r.time_millis),
            if Path::new(&r.path).exists() {
                r.path.clone()
            } else {
                "（文件已不存在）".to_string()
            }
        );
    }
    let input = read_line("输入序号进行操作（o=打开 d=删除 s=分享），回车返回: ");
    if input.is_empty() {
        return Ok(());
    }
    let mut parts = input.split_whitespace();
    let idx: usize = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
    let action = parts.next().unwrap_or("o").to_string();
    if idx == 0 || idx > records.len() {
        println!("序号无效。");
        return Ok(());
    }
    let rec = &records[idx - 1];
    let path = PathBuf::from(&rec.path);
    if !path.exists() {
        println!("文件不存在：{}", rec.path);
        return Ok(());
    }
    match action.as_str() {
        "o" | "open" => open_path(&path),
        "d" | "delete" => {
            let confirm = read_line(&format!("确认删除 {} ？(y/N): ", rec.name));
            if confirm.eq_ignore_ascii_case("y") {
                match std::fs::remove_file(&path) {
                    Ok(_) => {
                        println!("已删除。");
                        let key = path.to_string_lossy().to_string();
                        let mut recs = store::load_records();
                        recs.retain(|x| x.path != key);
                        let _ = store::save_records(&recs);
                    }
                    Err(e) => println!("删除失败：{}", e),
                }
            }
        }
        "s" | "share" => {
            let share = lan::start(vec![path.clone()], settings.lan_port)?;
            println!("分享地址：{}", share.url);
            println!("按回车停止…");
            let _ = read_line("");
            share.stop();
        }
        _ => println!("未识别的操作。"),
    }
    Ok(())
}

fn open_path(path: &Path) {
    let _ = std::process::Command::new("cmd")
        .args(["/C", "start", ""])
        .arg(path)
        .spawn();
}

fn selftest_flow(settings: &Settings, network: bool) -> Result<()> {
    let output_dir = PathBuf::from(&settings.output_dir);
    let temp_dir = store::app_dir().join("temp");
    let creds = std::env::var("HUSER")
        .ok()
        .zip(std::env::var("HPASS").ok())
        .filter(|(u, p)| !u.is_empty() && !p.is_empty());
    let opts = selftest::Options {
        output_dir: output_dir.clone(),
        temp_dir: temp_dir.clone(),
        network,
        site: settings.site.clone(),
        creds,
    };
    let report = selftest::run(&opts)?;
    let path = output_dir.join("自测报告.md");
    let mut notes = vec![
        format!("程序版本 v{}", VERSION),
        format!("站点 {}", settings.site),
        format!("临时目录 {}", temp_dir.display()),
    ];
    if report.failed() > 0 {
        let fails: Vec<String> = report
            .items
            .iter()
            .filter(|i| !i.ok)
            .map(|i| format!("{}：{}", i.name, i.detail))
            .collect();
        notes.push(format!("失败项：{}", fails.join("；")));
    }
    selftest::write_report(&report, &path, &notes)?;
    println!(
        "\n自测完成：{} 项，通过 {}，失败 {}",
        report.total(),
        report.passed(),
        report.failed()
    );
    println!("报告：{}", path.display());
    Ok(())
}

// ---------------------------------------------------------------- 命令行模式

fn cli(args: &[String]) -> Result<()> {
    let mut map: Vec<(String, String)> = vec![];
    let flags = [
        "selftest",
        "no-network",
        "boards",
        "records",
        "export",
        "share",
        "login",
        "no-images",
        "no-avatars",
        "no-author-detail",
        "help",
        "version",
    ];
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        if !a.starts_with("--") {
            bail!("无法识别的参数：{}", a);
        }
        let key = a.trim_start_matches("--").to_string();
        // 支持 --key=value 与 --key value 两种写法
        if let Some((k, v)) = key.split_once('=') {
            if k.is_empty() {
                bail!("无法识别的参数：{}", a);
            }
            map.push((k.to_string(), v.to_string()));
            i += 1;
            continue;
        }
        if flags.contains(&key.as_str()) {
            map.push((key, String::new()));
            i += 1;
        } else {
            let val = args.get(i + 1).cloned().unwrap_or_default();
            map.push((key, val));
            i += 2;
        }
    }
    // 参数白名单校验，避免拼写错误被静默忽略
    let valued = [
        "site",
        "output",
        "concurrency",
        "max-threads",
        "max-pages",
        "source",
        "board",
        "threads",
        "name",
        "user",
        "pass",
        "port",
        "file",
        "hold",
    ];
    for (k, _) in &map {
        if !flags.contains(&k.as_str()) && !valued.contains(&k.as_str()) {
            bail!("无法识别的参数：--{}（--help 查看用法）", k);
        }
    }

    let get = |k: &str| -> Option<String> {
        map.iter()
            .find(|(key, _)| key == k)
            .map(|(_, v)| v.clone())
            .filter(|v| !v.is_empty())
    };
    let has = |k: &str| map.iter().any(|(key, _)| key == k);

    if has("version") {
        println!("{} v{}", APP_NAME, VERSION);
        return Ok(());
    }
    if has("help") {
        print_help();
        return Ok(());
    }

    let mut settings = store::load_settings();
    if let Some(v) = get("site") {
        settings.site = http::normalize_base(&v);
    }
    if let Some(v) = get("output") {
        settings.output_dir = v;
    }
    if let Some(v) = get("concurrency") {
        if let Ok(n) = v.parse::<usize>() {
            settings.concurrency = n.clamp(1, 16);
        }
    }
    if let Some(v) = get("max-threads") {
        if let Ok(n) = v.parse::<usize>() {
            settings.max_threads = n.clamp(1, 500);
        }
    }
    if let Some(v) = get("max-pages") {
        if let Ok(n) = v.parse::<usize>() {
            settings.max_pages_per_thread = n.clamp(1, 40);
        }
    }
    if let Some(v) = get("source") {
        match SourceKind::from_key(&v) {
            Some(s) => settings.source = s,
            None => bail!("未知来源：{}", v),
        }
    }
    if let Some(v) = get("board") {
        settings.board_ids = v
            .split(',')
            .filter_map(|s| s.trim().parse::<u32>().ok())
            .collect();
    }
    if let Some(v) = get("threads") {
        settings.thread_ids = v
            .split(',')
            .filter_map(|s| s.trim().parse::<u32>().ok())
            .collect();
        if !settings.thread_ids.is_empty() {
            settings.source = SourceKind::ThreadIds;
        }
    }
    if has("no-images") {
        settings.include_images = false;
    }
    if has("no-avatars") {
        settings.include_avatars = false;
    }
    if has("no-author-detail") {
        settings.include_author_detail = false;
    }
    if let Some(v) = get("port") {
        match v.parse::<u16>() {
            Ok(n) if n >= 1024 => settings.lan_port = n,
            _ => bail!("端口非法：{}（可用 1024-65535）", v),
        }
    }

    if has("selftest") {
        let report = selftest::run(&selftest::Options {
            output_dir: PathBuf::from(&settings.output_dir),
            temp_dir: store::app_dir().join("temp"),
            network: !has("no-network"),
            site: settings.site.clone(),
            creds: std::env::var("HUSER")
                .ok()
                .zip(std::env::var("HPASS").ok())
                .filter(|(u, p)| !u.is_empty() && !p.is_empty()),
        })?;
        let path = PathBuf::from(&settings.output_dir).join("自测报告.md");
        selftest::write_report(&report, &path, &[format!("程序版本 v{}", VERSION)])?;
        println!(
            "\n自测完成：{} 项，通过 {}，失败 {}，报告 {}",
            report.total(),
            report.passed(),
            report.failed(),
            path.display()
        );
        if report.failed() > 0 {
            std::process::exit(2);
        }
        return Ok(());
    }

    let mut fetcher = build_fetcher(&settings);
    if let Some(dump) = store::load_cookie_dump() {
        fetcher.http.cookie_load(&dump);
    }
    let user = get("user").or_else(|| std::env::var("HUSER").ok());
    let mut pass = get("pass").or_else(|| std::env::var("HPASS").ok());
    let want_login = has("login") || (user.is_some() && pass.is_some());
    if want_login {
        let u = match user {
            Some(u) if !u.trim().is_empty() => u.trim().to_string(),
            _ => bail!("登录需要账号：--login --user 账号（或用环境变量 HUSER / HPASS）"),
        };
        if pass.as_deref().unwrap_or("").trim().is_empty() {
            println!("密码只用于本次登录，不写入磁盘、不写日志。");
            let typed = read_line("请输入密码后回车：");
            pass = Some(typed);
        }
        let p = pass.unwrap_or_default().trim().to_string();
        if p.is_empty() {
            bail!("密码为空，已取消登录");
        }
        let outcome = fetcher.login(&u, &p)?;
        println!("{}", outcome.message);
        if outcome.success {
            let _ = store::save_cookie_dump(&fetcher.http.cookie_dump());
        } else {
            bail!("登录失败，请检查账号密码");
        }
        if !has("boards")
            && !has("export")
            && !has("records")
            && !has("share")
            && !has("selftest")
        {
            return Ok(());
        }
    }

    if has("boards") {
        let boards = fetcher.boards()?;
        if boards.is_empty() {
            println!("没有取到板块。");
        }
        for b in boards {
            println!("{:>4}  {:<20}  {}", b.id, b.name, b.group);
        }
        return Ok(());
    }

    if has("records") {
        for (i, r) in store::load_records().iter().enumerate() {
            println!(
                "{:>2}) {}  {}  {}  {}",
                i + 1,
                r.name,
                store::human_size(r.size_bytes),
                format_ts(r.time_millis),
                r.path
            );
        }
        return Ok(());
    }

    if has("share") {
        let files: Vec<PathBuf> = match get("file") {
            Some(f) => vec![PathBuf::from(f)],
            None => store::load_records()
                .iter()
                .map(|r| PathBuf::from(&r.path))
                .filter(|p| p.exists())
                .collect(),
        };
        if files.is_empty() {
            bail!("没有可分享的文件");
        }
        let share = lan::start(files, settings.lan_port)?;
        println!("分享地址：{}", share.url);
        println!("文件数量：{}", share.file_count);
        let hold: u64 = get("hold").and_then(|v| v.parse().ok()).unwrap_or(0);
        if hold > 0 {
            println!("保持分享 {} 秒（Ctrl+C 可提前结束）…", hold);
            std::thread::sleep(std::time::Duration::from_secs(hold));
        } else {
            println!("按回车停止分享…");
            let _ = read_line("");
        }
        share.stop();
        return Ok(());
    }

    if has("export") {
        if settings.source.needs_login() && !fetcher.is_logged_in() {
            bail!("来源「{}」需要登录：先运行 --login --user 账号（密码运行时输入），或设置环境变量 HUSER / HPASS", settings.source.label());
        }
        let boards: Vec<Board> = if settings.source.needs_board() {
            fetcher.boards().unwrap_or_default()
        } else {
            vec![]
        };
        let targets = fetcher.collect_targets(
            settings.source,
            &settings.board_ids,
            &settings.thread_ids,
            settings.max_threads,
            &boards,
        )?;
        if targets.is_empty() {
            bail!(
                "没有收集到主题（来源：{}，板块：{:?}，登录状态：{}）",
                settings.source.label(),
                settings.board_ids,
                if fetcher.is_logged_in() { "已登录" } else { "未登录" }
            );
        }
        println!("待抓取 {} 个主题", targets.len());
        let opts = export::ExportOptions {
            output_dir: PathBuf::from(&settings.output_dir),
            file_name: get("name").unwrap_or_else(|| epub::default_book_title(settings.source.label())),
            include_images: settings.include_images,
            include_avatars: settings.include_avatars,
            include_author_detail: settings.include_author_detail,
            concurrency: settings.concurrency,
            max_pages_per_thread: settings.max_pages_per_thread as u32,
        };
        let outcome = export::export(
            &fetcher,
            &targets,
            settings.source.label(),
            &http::host_of(&settings.site),
            &opts,
        )?;
        println!(
            "完成：{}（{} 主题 / {} 层 / {} 图，{}，用时 {}）",
            outcome.epub.path,
            outcome.threads_done,
            outcome.posts,
            outcome.images_ok,
            store::human_size(outcome.epub.size_bytes),
            store::format_duration(outcome.seconds)
        );
        if !outcome.threads_failed.is_empty() {
            println!("失败主题：");
            for (tid, title, err) in outcome.threads_failed.iter().take(10) {
                println!("  - {}（{}）：{}", progress::truncate(title, 30), tid, err);
            }
            if outcome.threads_failed.len() > 10 {
                println!("  …… 另有 {} 个未列出", outcome.threads_failed.len() - 10);
            }
        }
        return Ok(());
    }

    print_help();
    Ok(())
}

fn print_help() {
    println!("{} v{}", APP_NAME, VERSION);
    println!("\n用法：hipda-eink.exe [选项]");
    println!("  不带参数运行 = 交互菜单\n");
    println!("  --login  --user 账号 --pass 密码（也可用环境变量 HUSER / HPASS）");
    println!("  --boards                 列出板块");
    println!("  --export --source 来源   抓取并导出 EPUB");
    println!("  --source KEY             来源：favorites | board_all | board_digest | today_new | today_replied | reply_ranking | thread_ids");
    println!("  --board 6,2              板块 fid，多选用逗号");
    println!("  --threads 123,456        指定主题 tid");
    println!("  --max-threads N          抓取主题上限");
    println!("  --max-pages N            单主题页数上限");
    println!("  --output 目录            输出目录");
    println!("  --name 书名              EPUB 文件名（不含扩展名）");
    println!("  --concurrency N          并发数");
    println!("  --no-images              不导出正文图片");
    println!("  --no-avatars             不导出头像");
    println!("  --no-author-detail       不导出作者详细信息（默认导出用户组/等级/UID/帖子/积分/精华/注册时间/在线时间/来自）");
    println!("  --records                列出产出文件");
    println!("  --share [--file 路径]    局域网分享");
    println!("  --hold 秒                分享保持时长（默认等回车停止）");
    println!("  --port N                 分享端口（8080-8099）");
    println!("  --selftest [--no-network] 全面自测");
    println!("  --help                   显示本帮助");
    println!("  --version                显示版本");
}

// ---------------------------------------------------------------- 工具

fn read_line(prompt: &str) -> String {
    print!("{}", prompt);
    let _ = io::stdout().flush();
    let mut s = String::new();
    if io::stdin().read_line(&mut s).is_err() {
        return String::new();
    }
    s.trim().to_string()
}

fn ask(prompt: &str, default: &str) -> String {
    let p = if default.is_empty() {
        format!("{}: ", prompt)
    } else {
        format!("{} [{}]: ", prompt, default)
    };
    let v = read_line(&p);
    if v.is_empty() {
        default.to_string()
    } else {
        v
    }
}

fn pause() {
    let _ = read_line("\n按回车关闭窗口…");
}

fn format_ts(millis: u64) -> String {
    use chrono::TimeZone;
    let secs = (millis / 1000) as i64;
    match chrono::Local.timestamp_opt(secs, 0).single() {
        Some(dt) => dt.format("%Y-%m-%d %H:%M").to_string(),
        None => "-".to_string(),
    }
}
