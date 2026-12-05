//! 全面自测：离线解析/导出、局域网服务、可选联网与端到端。

use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::time::Instant;

use anyhow::Result;

use crate::fixtures;
use crate::model::ThreadContent;

pub struct Item {
    pub name: String,
    pub ok: bool,
    pub detail: String,
}

pub struct Report {
    pub items: Vec<Item>,
    pub started: Instant,
}

impl Report {
    pub fn new() -> Report {
        Report {
            items: vec![],
            started: Instant::now(),
        }
    }

    pub fn check(&mut self, name: &str, ok: bool, detail: impl Into<String>) {
        let detail = detail.into();
        let mark = if ok { "通过" } else { "失败" };
        println!("  [{}] {} —— {}", mark, name, detail);
        self.items.push(Item {
            name: name.to_string(),
            ok,
            detail,
        });
    }

    pub fn passed(&self) -> usize {
        self.items.iter().filter(|i| i.ok).count()
    }

    pub fn failed(&self) -> usize {
        self.items.iter().filter(|i| !i.ok).count()
    }

    pub fn total(&self) -> usize {
        self.items.len()
    }
}

pub struct Options {
    pub output_dir: PathBuf,
    pub temp_dir: PathBuf,
    pub network: bool,
    pub site: String,
    pub creds: Option<(String, String)>,
}

pub fn run(opts: &Options) -> Result<Report> {
    let mut rep = Report::new();
    println!("\n=== 1. 环境与文件系统 ===");
    test_env(&mut rep, opts);
    println!("\n=== 2. URL 与文件名工具 ===");
    test_urls(&mut rep);
    println!("\n=== 3. HTML 解析（离线样张）===");
    let parsed = test_parse(&mut rep);
    println!("\n=== 4. 正文渲染与图片映射 ===");
    let rendered = test_render(&mut rep, &parsed, opts);
    println!("\n=== 5. 图片识别与候选 ===");
    test_images(&mut rep);
    println!("\n=== 6. EPUB 打包与结构校验 ===");
    let epub_path = test_epub(&mut rep, &rendered, opts);
    println!("\n=== 7. 局域网分享服务 ===");
    if let Some(path) = &epub_path {
        test_lan(&mut rep, path);
    } else {
        rep.check("局域网分享", false, "缺少 EPUB 测试文件，跳过");
    }
    println!("\n=== 8. 编码解码 ===");
    test_decode(&mut rep);
    if opts.network {
        println!("\n=== 9. 站点连通性 ===");
        test_network(&mut rep, opts);
        if let Some((u, p)) = &opts.creds {
            println!("\n=== 10. 端到端（登录 + 抓取 + 导出）===");
            test_end_to_end(&mut rep, opts, u, p);
        }
    } else {
        rep.check("站点连通性", true, "已按参数跳过联网测试");
    }
    Ok(rep)
}

fn test_env(rep: &mut Report, opts: &Options) {
    let _ = std::fs::create_dir_all(&opts.output_dir);
    let probe = opts.output_dir.join(".write_probe");
    let ok = std::fs::write(&probe, b"ok").is_ok();
    let _ = std::fs::remove_file(&probe);
    rep.check(
        "输出目录可写",
        ok,
        format!("{}", opts.output_dir.display()),
    );
    let app = crate::store::app_dir();
    rep.check("配置目录可用", app.exists(), app.display().to_string());

    let s = crate::store::load_settings();
    rep.check(
        "设置读写",
        crate::store::save_settings(&s).is_ok(),
        format!(
            "站点 {}，并发 {}，端口 {}",
            s.site, s.concurrency, s.lan_port
        ),
    );
    rep.check(
        "产出记录读写",
        crate::store::save_records(&crate::store::load_records()).is_ok(),
        format!("已记录 {} 条", crate::store::load_records().len()),
    );
}

fn test_urls(rep: &mut Report) {
    use crate::parse::extract_tid;
    let cases = [
        ("viewthread.php?tid=12345&extra=page%3D1", Some(12345u32)),
        ("https://www.4d4y.com/forum/viewthread.php?tid=6", Some(6u32)),
        ("forumdisplay.php?fid=6", None),
    ];
    let mut ok = true;
    let mut detail = String::new();
    for (url, expect) in cases {
        let got = extract_tid(url);
        if got != expect {
            ok = false;
            detail.push_str(&format!("{} → {:?}（期望 {:?}）", url, got, expect));
        }
    }
    rep.check(
        "extract_tid",
        ok,
        if detail.is_empty() {
            "3 组用例全部匹配".to_string()
        } else {
            detail
        },
    );

    let base = "https://www.4d4y.com/forum/attachments/month_2612/a.jpg";
    let cands = crate::images::candidate_urls(base);
    rep.check(
        "正文图片候选 URL",
        cands.len() >= 3
            && cands.iter().any(|c| c.contains("/attachments/") && !c.contains("/forum/"))
            && cands.iter().any(|c| c.starts_with("http://")),
        format!("生成 {} 个候选：{}", cands.len(), cands.join(" | ")),
    );

    let att = crate::images::candidate_urls("https://www.4d4y.com/forum/attachment.php?aid=99");
    rep.check(
        "attachment.php 候选互换",
        att.iter().any(|c| c.contains("forum.php?mod=attachment")),
        format!("{} 个候选", att.len()),
    );

    let av = crate::images::avatar_candidates(
        "https://www.4d4y.com/forum/uc_server/data/avatar/000/00/00/12_avatar_big.jpg",
    );
    rep.check(
        "头像优先小尺寸",
        av.first()
            .map(|s| s.contains("_avatar_small"))
            .unwrap_or(false),
        format!("首选 {}", av.first().cloned().unwrap_or_default()),
    );

    let name = crate::epub::safe_file_name("测试:标题/含*非法?字符 \"引号\"", "fallback");
    rep.check(
        "文件名清洗",
        !name.contains(':') && !name.contains('/') && !name.contains('*') && !name.contains('?'),
        format!("→ {}", name),
    );

    let long = crate::epub::safe_file_name(&"长".repeat(200), "fallback");
    rep.check(
        "超长标题截断",
        long.chars().count() <= 80,
        format!("{} 字", long.chars().count()),
    );
}

struct ParsedFixture {
    content: ThreadContent,
    board_count: usize,
    thread_count: usize,
    page_count: u32,
}

fn test_parse(rep: &mut Report) -> ParsedFixture {
    let boards = crate::parse::parse_boards(fixtures::index_page());
    rep.check(
        "板块列表解析",
        boards.len() == 3 && boards.iter().any(|b| b.id == 6 && b.name == "E-INK"),
        format!(
            "{} 个板块：{}",
            boards.len(),
            boards
                .iter()
                .map(|b| format!("{}({})", b.name, b.id))
                .collect::<Vec<_>>()
                .join("、")
        ),
    );

    let (list, pages) = crate::parse::parse_thread_list(
        fixtures::forumdisplay_page(),
        "https://www.4d4y.com/forum/forumdisplay.php?fid=6",
        6,
        fixtures::BOARD_NAME,
    );
    let first = list.first();
    rep.check(
        "主题列表解析",
        list.len() == 3
            && first.map(|t| t.tid == 9001 && t.title.contains("墨水屏")).unwrap_or(false),
        format!(
            "{} 个主题，首条 tid={} 回复={}，页码 {}",
            list.len(),
            first.map(|t| t.tid).unwrap_or(0),
            first.map(|t| t.replies).unwrap_or(0),
            pages
        ),
    );
    rep.check(
        "回复数/最后回复解析",
        first
            .map(|t| t.replies == 128 && t.last_post.contains("2026-12-01"))
            .unwrap_or(false),
        first
            .map(|t| format!("回复 {} · 最后回复 {}", t.replies, t.last_post))
            .unwrap_or_default(),
    );

    let (posts, page_count, title) =
        crate::parse::parse_viewthread(fixtures::viewthread_page(), fixtures::TID);
    let (probe_html, probe_imgs) = crate::parse::normalize_body(
        "<p>甲段</p><br/>乙段<img src=\"https://x.test/a.jpg\" alt=\"图\"/><img src=\"https://x.test/smilies/b.gif\" alt=\"[微笑]\"/>",
    );
    rep.check(
        "图片夹在文中不丢",
        probe_html.contains("%IMG0%"),
        format!(
            "图 {} 张，输出：{}",
            probe_imgs.len(),
            crate::progress::truncate(&probe_html, 200)
        ),
    );
    rep.check(
        "楼层解析",
        posts.len() == 2 && posts[0].floor == 1 && posts[1].floor == 2,
        format!("{} 层，标题「{}」", posts.len(), title),
    );
    rep.check(
        "正文图片抽取（表情剔除）",
        posts.len() == 2 && posts[0].images.len() == 1 && posts[1].images.len() == 1,
        format!(
            "1 楼 {} 张，2 楼 {} 张",
            posts.first().map(|p| p.images.len()).unwrap_or(0),
            posts.get(1).map(|p| p.images.len()).unwrap_or(0)
        ),
    );
    rep.check(
        "引用与签名解析",
        posts.get(1).and_then(|p| p.quote.clone()).is_some()
            && posts.first().and_then(|p| p.signature.clone()).is_some(),
        format!(
            "引用：{} · 签名：{}",
            posts.get(1).and_then(|p| p.quote.clone()).unwrap_or_default(),
            posts.first().and_then(|p| p.signature.clone()).unwrap_or_default()
        ),
    );
    rep.check(
        "头像解析",
        posts
            .first()
            .and_then(|p| p.avatar.clone())
            .map(|a| a.contains("_avatar_small"))
            .unwrap_or(false),
        posts
            .first()
            .and_then(|p| p.avatar.clone())
            .unwrap_or_else(|| "无".to_string()),
    );
    rep.check(
        "分页页数解析",
        page_count == 2,
        format!("最大页 {}", page_count),
    );
    let first_body = posts
        .first()
        .map(|p| p.body_html.clone())
        .unwrap_or_default();
    rep.check(
        "正文段落结构",
        first_body.contains("class=\"tx\"") && first_body.contains("%IMG0%"),
        format!(
            "正文 {} 字节，p.tx={}，%IMG0%={}，片段：{}",
            first_body.len(),
            first_body.contains("class=\"tx\""),
            first_body.contains("%IMG0%"),
            crate::progress::truncate(&first_body, 160)
        ),
    );

    // 作者详细信息：用户组 / 等级 / UID / 帖子 / 积分 / 精华 / 注册时间 / 在线时间 / 最后登录 / 来自
    let info = posts
        .first()
        .map(|p| p.author_info.clone())
        .unwrap_or_default();
    let pick = |k: &str| {
        info.iter()
            .find(|(key, _)| key == k)
            .map(|(_, v)| v.clone())
            .unwrap_or_default()
    };
    rep.check(
        "作者详细信息解析",
        pick("UID") == "12"
            && pick("用户组") == "老鸟"
            && pick("等级") == "6"
            && pick("帖子") == "2048"
            && pick("积分") == "88"
            && pick("精华") == "3"
            && pick("注册时间") == "2009-6-24"
            && pick("来自") == "上海",
        format!("解析出 {} 项：{}", info.len(), info
            .iter()
            .map(|(k, v)| format!("{}={}", k, v))
            .collect::<Vec<_>>()
            .join(" / ")),
    );

    let content = ThreadContent {
        tid: fixtures::TID,
        title: "大家用什么阅读器看 PDF".to_string(),
        url: "https://www.4d4y.com/forum/viewthread.php?tid=9002".to_string(),
        board_name: fixtures::BOARD_NAME.to_string(),
        posts,
        page_count,
        error: None,
    };
    ParsedFixture {
        content,
        board_count: boards.len(),
        thread_count: list.len(),
        page_count,
    }
}

struct Rendered {
    html: String,
    chapter_title: String,
    media: Vec<(String, Vec<u8>)>,
}

fn fake_image(kind: &str) -> Vec<u8> {
    let mut bytes: Vec<u8> = match kind {
        "png" => vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A],
        _ => vec![0xFF, 0xD8, 0xFF, 0xE0],
    };
    while bytes.len() < 256 {
        bytes.push(bytes.len() as u8);
    }
    bytes
}

fn test_render(rep: &mut Report, parsed: &ParsedFixture, _opts: &Options) -> Rendered {
    use std::collections::BTreeMap;
    let mut body_map = BTreeMap::new();
    let mut avatar_map = BTreeMap::new();
    let mut fail_reason = BTreeMap::new();
    let mut media: Vec<(String, Vec<u8>)> = vec![];

    let mut seq = 0;
    for p in &parsed.content.posts {
        for url in &p.images {
            seq += 1;
            let name = format!("images/img_{:04}.jpg", seq);
            body_map.insert(url.clone(), name.clone());
            media.push((name, fake_image("jpg")));
        }
        if let Some(av) = &p.avatar {
            if !avatar_map.contains_key(av) {
                seq += 1;
                let name = format!("images/av_{:04}.jpg", seq);
                avatar_map.insert(av.clone(), name.clone());
                media.push((name, fake_image("jpg")));
            }
        }
    }
    fail_reason.insert(
        "https://www.4d4y.com/forum/attachments/month_2612/missing.jpg".to_string(),
        "连接超时".to_string(),
    );

    let html = crate::export::render_thread(&parsed.content, &body_map, &avatar_map, &fail_reason);
    rep.check(
        "章节渲染不含占位符",
        !html.contains("%IMG"),
        format!("{} 字节", html.len()),
    );
    rep.check(
        "楼层卡片与行内头像",
        html.contains("class=\"post\"")
            && html.contains("class=\"av\"")
            && html.contains("class=\"floor\"")
            && html.contains("class=\"author-info\""),
        "含 post / av / floor / author-info 结构",
    );
    rep.check(
        "作者详情行渲染",
        html.contains("class=\"author-detail\"") && html.contains("UID 12") && html.contains("精华 3"),
        "含 author-detail 结构",
    );
    rep.check(
        "图片路径相对化",
        html.contains("../images/img_0001.jpg"),
        format!(
            "<img> 共 {} 处，片段：{}",
            html.matches("<img").count(),
            crate::progress::truncate(&html, 220)
        ),
    );

    let miss = crate::export::render_thread(
        &ThreadContent {
            tid: 1,
            title: "失败占位".to_string(),
            url: String::new(),
            board_name: String::new(),
            posts: vec![crate::model::Post {
                floor: 1,
                author: "tester".to_string(),
                uid: String::new(),
                posted_at: "2026-12-02 10:00".to_string(),
                body_html: "<p class=\"tx img-p\"><img src=\"%IMG0%\" alt=\"x\"/></p>".to_string(),
                images: vec![
                    "https://www.4d4y.com/forum/attachments/month_2612/missing.jpg".to_string(),
                ],
                quote: None,
                avatar: None,
                signature: None,
                is_op: true,
                author_info: vec![
                    ("UID".to_string(), "513012".to_string()),
                    ("用户组".to_string(), "老鸟".to_string()),
                ],
            }],
            page_count: 1,
            error: None,
        },
        &body_map,
        &avatar_map,
        &fail_reason,
    );
    rep.check(
        "图片失败占位",
        miss.contains("图片未下载") && miss.contains("连接超时"),
        "失败图片写入原因占位",
    );

    Rendered {
        html,
        chapter_title: parsed.content.title.clone(),
        media,
    }
}

fn test_images(rep: &mut Report) {
    let png = fake_image("png");
    let jpg = fake_image("jpg");
    let gif = b"GIF89a__________".to_vec();
    let webp = {
        let mut v = b"RIFF____WEBP".to_vec();
        v.extend_from_slice(&[0u8; 16]);
        v
    };
    let bmp = {
        let mut v = b"BM".to_vec();
        v.extend_from_slice(&[0u8; 32]);
        v
    };
    let cases = [
        ("PNG", png.as_slice(), "", "png"),
        ("JPEG", jpg.as_slice(), "", "jpg"),
        ("GIF", gif.as_slice(), "", "gif"),
        ("WEBP", webp.as_slice(), "", "webp"),
        ("BMP", bmp.as_slice(), "", "bmp"),
        ("Content-Type 兜底", b"????".as_slice(), "image/png", "png"),
    ];
    let mut ok = true;
    let mut detail = String::new();
    for (label, bytes, ct, expect) in cases {
        let got = crate::images::detect_ext(bytes, ct);
        if got != expect {
            ok = false;
            detail.push_str(&format!("{} 得到 {}（期望 {}）；", label, got, expect));
        }
    }
    rep.check(
        "图片格式识别",
        ok,
        if detail.is_empty() {
            "6 组魔数/类型用例全部正确".to_string()
        } else {
            detail
        },
    );
    rep.check(
        "体积阈值常量",
        crate::images::MIN_BYTES == 128 && crate::images::MAX_BYTES == 12 * 1024 * 1024,
        format!(
            "最小 {} 字节，最大 {} 字节",
            crate::images::MIN_BYTES,
            crate::images::MAX_BYTES
        ),
    );
}

fn test_epub(rep: &mut Report, rendered: &Rendered, opts: &Options) -> Option<PathBuf> {
    let _ = std::fs::create_dir_all(&opts.temp_dir);
    let path = opts.temp_dir.join("自测样张.epub");
    let media: Vec<crate::epub::MediaItem> = rendered
        .media
        .iter()
        .map(|(name, bytes)| crate::epub::MediaItem {
            file_name: name.clone(),
            bytes: bytes.clone(),
        })
        .collect();
    let chapters = vec![crate::epub::Chapter {
        file_name: "thread_0001_9002.xhtml".to_string(),
        id: "ch0001".to_string(),
        title: rendered.chapter_title.clone(),
        xhtml: crate::epub::xhtml_shell(
            &rendered.chapter_title,
            &format!(
                "<h1 class=\"thread-title\">{}</h1>\n{}",
                rendered.chapter_title, rendered.html
            ),
        ),
        media_paths: media.iter().map(|m| m.file_name.clone()).collect(),
    }];
    let meta = crate::epub::BookMeta {
        title: "自测样张".to_string(),
        author: "HiPDA 论坛".to_string(),
        source_label: "自测".to_string(),
        site_label: "www.4d4y.com".to_string(),
        created: crate::store::now_stamp(),
        thread_count: 1,
        post_count: 2,
        image_count: media.len(),
    };

    match crate::epub::write_epub(&path, &meta, &chapters, &media) {
        Ok(res) => {
            rep.check(
                "EPUB 写入",
                res.size_bytes > 0,
                format!("{} 字节 → {}", res.size_bytes, res.path),
            );
        }
        Err(e) => {
            rep.check("EPUB 写入", false, format!("{}", e));
            return None;
        }
    }

    match crate::epub::verify_epub(&path) {
        Ok(check) => rep.check("EPUB 结构校验", check.ok, check.message),
        Err(e) => rep.check("EPUB 结构校验", false, format!("{}", e)),
    }

    // 官方规范级检查：XHTML 语法兼容（裸 & / 非法控制字符 / 断链）
    let (xfiles, xissues) = xhtml_scan(&path);
    rep.check(
        "XHTML 规范级校验",
        xissues.is_empty() && xfiles > 0,
        if xissues.is_empty() {
            format!("{} 个 XHTML 文件：无裸实体、无非法字符、无断链", xfiles)
        } else {
            xissues.join("；")
        },
    );

    // 兜底清洗函数本身
    let raw = "<p>A & B &amp; C &#65; &am</p>\u{1}尾";
    let fixed = crate::parse::sanitize_xhtml(raw);
    rep.check(
        "XHTML 兜底清洗",
        fixed.contains("A &amp; B &amp; C &#65; &amp;am") && !fixed.contains('\u{1}'),
        fixed,
    );

    let opf_probe = crate::epub::read_entry(&path, "OEBPS/content.opf").unwrap_or_default();
    let modified = regex::Regex::new(
        r#"<meta property="dcterms:modified">\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}Z</meta>"#,
    )
    .unwrap();
    rep.check(
        "EPUB3 修改时间格式",
        modified.is_match(&opf_probe),
        "dcterms:modified 为规范要求的 CCYY-MM-DDThh:mm:ssZ",
    );

    let css = crate::epub::read_entry(&path, "OEBPS/style.css").unwrap_or_default();
    let css_rules = [
        "line-height: 1.62",
        "font-size: 112%",
        "border-bottom: 2px solid #000000",
        "border: 1px solid #000000",
        "border-radius: 8px",
        "width: 1.7em",
        "text-indent: 2em",
    ];
    let missing: Vec<&str> = css_rules
        .iter()
        .filter(|r| !css.contains(**r))
        .cloned()
        .collect();
    rep.check(
        "墨水屏样式规则",
        missing.is_empty(),
        if missing.is_empty() {
            format!("6 条关键规则齐全（样式 v{}）", crate::epub::VERSION)
        } else {
            format!("缺少：{}", missing.join("、"))
        },
    );

    let chapter = crate::epub::read_entry(&path, "OEBPS/text/thread_0001_9002.xhtml").unwrap_or_default();
    rep.check(
        "章节 XHTML 合法",
        chapter.starts_with("<?xml")
            && chapter.contains("xmlns=\"http://www.w3.org/1999/xhtml\"")
            && chapter.contains("class=\"post\""),
        format!("{} 字节", chapter.len()),
    );

    let names = crate::epub::entry_names(&path).unwrap_or_default();
    let imgs: Vec<&String> = names.iter().filter(|n| n.starts_with("OEBPS/images/")).collect();
    rep.check(
        "图片条目落盘",
        imgs.len() == media.len() && !imgs.is_empty(),
        format!("{} 个图片条目", imgs.len()),
    );

    let opf = crate::epub::read_entry(&path, "OEBPS/content.opf").unwrap_or_default();
    rep.check(
        "OPF 清单与 spine",
        opf.contains("media-type=\"application/xhtml+xml\"")
            && opf.contains("<itemref idref=\"ch0001\"/>")
            && opf.contains("images/img_0001.jpg"),
        "manifest 与 spine 引用完整",
    );

    let ncx = crate::epub::read_entry(&path, "OEBPS/toc.ncx").unwrap_or_default();
    rep.check(
        "NCX 目录",
        ncx.contains("navMap") && ncx.contains("thread_0001_9002.xhtml"),
        format!("{} 字节", ncx.len()),
    );

    Some(path)
}

/// 检查 EPUB 内所有 XHTML：裸实体、非法控制字符、相对引用可达
fn xhtml_scan(path: &Path) -> (usize, Vec<String>) {
    let names = crate::epub::entry_names(path).unwrap_or_default();
    let set: std::collections::HashSet<String> = names.iter().cloned().collect();
    let mut issues: Vec<String> = Vec::new();
    let mut files = 0usize;
    for name in &names {
        if !name.ends_with(".xhtml") {
            continue;
        }
        files += 1;
        let text = match crate::epub::read_entry(path, name) {
            Ok(t) => t,
            Err(_) => continue,
        };
        if crate::parse::sanitize_xhtml(&text) != text {
            issues.push(format!("{}：含裸 & 或非法控制字符", name));
        }
        let base = name.rsplit_once('/').map(|(d, _)| d.to_string()).unwrap_or_default();
        for attr in ["href=\"", "src=\""] {
            let mut rest = text.as_str();
            while let Some(pos) = rest.find(attr) {
                rest = &rest[pos + attr.len()..];
                let end = match rest.find('"') {
                    Some(e) => e,
                    None => break,
                };
                let target = &rest[..end];
                if target.is_empty() || target.starts_with("http") || target.starts_with('#') {
                    continue;
                }
                let rel = target.split('#').next().unwrap_or("").trim();
                let mut parts: Vec<&str> = base.split('/').filter(|s| !s.is_empty()).collect();
                for seg in rel.split('/') {
                    match seg {
                        ".." => {
                            parts.pop();
                        }
                        "." => {}
                        "" => {}
                        other => parts.push(other),
                    }
                }
                let full = parts.join("/");
                if !set.contains(&full) {
                    issues.push(format!("{}：引用不存在 {}", name, target));
                }
            }
        }
    }
    (files, issues)
}

struct HttpResponse {
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

fn http_call(port: u16, method: &str, path: &str, extra: &[(&str, &str)]) -> Result<HttpResponse> {
    let mut stream = TcpStream::connect(("127.0.0.1", port))?;
    stream.set_read_timeout(Some(std::time::Duration::from_secs(8)))?;
    let mut req = format!(
        "{} {} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nConnection: close\r\nUser-Agent: selftest\r\n",
        method, path, port
    );
    for (k, v) in extra {
        req.push_str(&format!("{}: {}\r\n", k, v));
    }
    req.push_str("\r\n");
    stream.write_all(req.as_bytes())?;
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw)?;
    let split = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or_else(|| anyhow::anyhow!("响应头不完整"))?;
    let head = String::from_utf8_lossy(&raw[..split]).to_string();
    let body = raw[split + 4..].to_vec();
    let mut lines = head.lines();
    let status_line = lines.next().unwrap_or("");
    let status: u16 = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    let mut headers = vec![];
    for line in lines {
        if let Some(pos) = line.find(':') {
            headers.push((
                line[..pos].trim().to_lowercase(),
                line[pos + 1..].trim().to_string(),
            ));
        }
    }
    Ok(HttpResponse {
        status,
        headers,
        body,
    })
}

fn test_lan(rep: &mut Report, file: &Path) {
    let share = match crate::lan::start(vec![file.to_path_buf()], 18080) {
        Ok(s) => s,
        Err(e) => {
            rep.check("局域网服务启动", false, format!("{}", e));
            return;
        }
    };
    if !crate::lan::wait_ready(share.port) {
        rep.check("局域网服务启动", false, "端口未就绪".to_string());
        share.stop();
        return;
    }
    rep.check(
        "局域网服务启动",
        true,
        format!("{}（端口 {}，口令 {}）", share.url, share.port, share.token),
    );

    let root = http_call(share.port, "GET", "/", &[]);
    rep.check(
        "根路径跳转",
        root.as_ref().map(|r| r.status == 302).unwrap_or(false),
        format!(
            "HTTP {}",
            root.as_ref().map(|r| r.status).unwrap_or(0)
        ),
    );

    let index = http_call(share.port, "GET", &format!("/{}/", share.token), &[]);
    let index_ok = index
        .as_ref()
        .map(|r| r.status == 200 && String::from_utf8_lossy(&r.body).contains("可下载文件"))
        .unwrap_or(false);
    rep.check(
        "文件列表页",
        index_ok,
        format!("HTTP {}", index.as_ref().map(|r| r.status).unwrap_or(0)),
    );

    let bad = http_call(share.port, "GET", "/wrong-token/", &[]);
    rep.check(
        "错误口令拒绝",
        bad.as_ref().map(|r| r.status == 404).unwrap_or(false),
        format!("HTTP {}", bad.as_ref().map(|r| r.status).unwrap_or(0)),
    );

    let total = std::fs::metadata(file).map(|m| m.len()).unwrap_or(0);
    let head = http_call(share.port, "HEAD", &format!("/{}/f/0", share.token), &[]);
    let head_ok = head
        .as_ref()
        .map(|r| r.status == 200 && r.body.is_empty())
        .unwrap_or(false);
    rep.check(
        "HEAD 请求",
        head_ok,
        format!(
            "HTTP {}，响应体 {} 字节，Content-Length 头 {}",
            head.as_ref().map(|r| r.status).unwrap_or(0),
            head.as_ref().map(|r| r.body.len()).unwrap_or(0),
            head.as_ref().ok()
                .and_then(|r| r
                    .headers
                    .iter()
                    .find(|(k, _)| k == "content-length")
                    .map(|(_, v)| v.clone()))
                .unwrap_or_else(|| "无".to_string())
        ),
    );

    let full = http_call(share.port, "GET", &format!("/{}/f/0", share.token), &[]);
    let len_ok = full
        .as_ref()
        .map(|r| r.status == 200 && r.body.len() as u64 == total)
        .unwrap_or(false);
    rep.check(
        "完整下载",
        len_ok,
        format!(
            "HTTP {}，{} / {} 字节",
            full.as_ref().map(|r| r.status).unwrap_or(0),
            full.as_ref().map(|r| r.body.len()).unwrap_or(0),
            total
        ),
    );

    let part = http_call(
        share.port,
        "GET",
        &format!("/{}/f/0", share.token),
        &[("Range", "bytes=0-99")],
    );
    let part_ok = part
        .as_ref()
        .map(|r| r.status == 206 && r.body.len() == 100)
        .unwrap_or(false);
    rep.check(
        "Range 断点续传",
        part_ok,
        format!(
            "HTTP {}，{} 字节",
            part.as_ref().map(|r| r.status).unwrap_or(0),
            part.as_ref().map(|r| r.body.len()).unwrap_or(0)
        ),
    );

    let disp = full
        .as_ref()
        .ok()
        .and_then(|r| {
            r.headers
                .iter()
                .find(|(k, _)| k == "content-disposition")
                .map(|(_, v)| v.clone())
        })
        .unwrap_or_default();
    rep.check(
        "中文文件名下载头",
        disp.contains("filename*=UTF-8''"),
        disp,
    );

    share.stop();
    std::thread::sleep(std::time::Duration::from_millis(200));
    rep.check(
        "服务停止",
        http_call(share.port, "GET", "/", &[]).is_err()
            || !crate::lan::wait_ready(share.port).then_some(true).unwrap_or(false),
        "关闭后端口不再响应",
    );
}

fn test_decode(rep: &mut Report) {
    let gbk = [0xD6u8, 0xD0, 0xCE, 0xC4];
    let decoded = crate::http::decode_html(&gbk, "text/html; charset=gbk");
    rep.check(
        "GBK 解码",
        decoded == "中文",
        format!("→ {}", decoded),
    );
    let utf8 = "中文测试".as_bytes();
    let d2 = crate::http::decode_html(utf8, "text/html; charset=utf-8");
    rep.check("UTF-8 解码", d2 == "中文测试", format!("→ {}", d2));
    let d3 = crate::http::decode_html("没有声明编码".as_bytes(), "text/html");
    rep.check("无声明编码回退", d3 == "没有声明编码", format!("→ {}", d3));
}

fn test_network(rep: &mut Report, opts: &Options) {
    let fetcher = crate::fetch::Fetcher::new(&opts.site);
    match fetcher.http.get(&fetcher.http.forum("logging.php?action=login")) {
        Ok(page) => {
            let has_formhash = page.text().contains("formhash");
            rep.check(
                "站点登录页可达",
                page.status < 400 && has_formhash,
                format!(
                    "HTTP {}，{} 字节，formhash {}",
                    page.status,
                    page.bytes.len(),
                    if has_formhash { "存在" } else { "缺失" }
                ),
            );
        }
        Err(e) => rep.check("站点登录页可达", false, format!("{}", e)),
    }
}

fn test_end_to_end(rep: &mut Report, opts: &Options, user: &str, pass: &str) {
    let fetcher = crate::fetch::Fetcher::new(&opts.site);
    match fetcher.login(user, pass) {
        Ok(outcome) => {
            rep.check(
                "账号登录",
                outcome.success,
                outcome.message.clone(),
            );
            if !outcome.success {
                return;
            }
        }
        Err(e) => {
            rep.check("账号登录", false, format!("{}", e));
            return;
        }
    }
    let boards = fetcher.boards().unwrap_or_default();
    rep.check(
        "登录后取板块",
        !boards.is_empty(),
        format!("{} 个板块", boards.len()),
    );
    let board_id = boards.first().map(|b| b.id).unwrap_or(6);
    let (targets, _) = match fetcher.thread_list(board_id, 1, false, false) {
        Ok(t) => t,
        Err(e) => {
            rep.check("主题列表抓取", false, format!("{}", e));
            return;
        }
    };
    rep.check(
        "主题列表抓取",
        !targets.is_empty(),
        format!("板块 {} 首页 {} 个主题", board_id, targets.len()),
    );
    let targets: Vec<_> = targets.into_iter().take(2).collect();
    let export_opts = crate::export::ExportOptions {
        output_dir: opts.temp_dir.clone(),
        file_name: "自测-端到端.epub".to_string(),
        include_images: false,
        include_avatars: false,
        include_author_detail: true,
        concurrency: 4,
        max_pages_per_thread: 1,
    };
    match crate::export::export(&fetcher, &targets, "自测", "4d4y", &export_opts) {
        Ok(outcome) => {
            let path = PathBuf::from(&outcome.epub.path);
            let check = crate::epub::verify_epub(&path).ok();
            rep.check(
                "端到端导出（真实站点）",
                check.as_ref().map(|c| c.ok).unwrap_or(false),
                format!(
                    "{} 主题 / {} 层 / {} 张图 · {} · 用时 {}",
                    outcome.threads_done,
                    outcome.posts,
                    outcome.images_ok,
                    crate::store::human_size(outcome.epub.size_bytes),
                    crate::store::format_duration(outcome.seconds)
                ),
            );
        }
        Err(e) => rep.check("端到端导出（真实站点）", false, format!("{}", e)),
    }
}

/// 把自测结果写成 Markdown 报告
pub fn write_report(rep: &Report, path: &Path, extra_notes: &[String]) -> Result<()> {
    let mut md = String::new();
    md.push_str("# 全面自测报告\n\n");
    md.push_str(&format!(
        "- 时间：{}\n- 用例：{} 项 · 通过 {} · 失败 {}\n- 耗时：{}\n\n",
        crate::store::now_stamp(),
        rep.total(),
        rep.passed(),
        rep.failed(),
        crate::store::format_duration(rep.started.elapsed().as_secs_f64())
    ));
    md.push_str("| # | 用例 | 结果 | 详情 |\n|---|---|---|---|\n");
    for (i, item) in rep.items.iter().enumerate() {
        md.push_str(&format!(
            "| {} | {} | {} | {} |\n",
            i + 1,
            item.name,
            if item.ok { "通过" } else { "失败" },
            item.detail.replace('|', "／")
        ));
    }
    if !extra_notes.is_empty() {
        md.push_str("\n## 备注\n\n");
        for n in extra_notes {
            md.push_str(&format!("- {}\n", n));
        }
    }
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    std::fs::write(path, md)?;
    Ok(())
}
