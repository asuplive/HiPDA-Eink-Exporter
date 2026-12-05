//! Discuz! 7.2 HTML 解析（纯函数，便于离线夹具测试）。

use scraper::{Html, Selector};

use crate::model::{Board, Post, ThreadSummary};

fn sel(s: &str) -> Selector {
    Selector::parse(s).expect("选择器非法")
}

pub fn extract_tid(url: &str) -> Option<u32> {
    let idx = url.find("tid=")?;
    let rest = &url[idx + 4..];
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse().ok()
}

fn extract_fid(url: &str) -> Option<u32> {
    let idx = url.find("fid=")?;
    let rest = &url[idx + 4..];
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse().ok()
}

fn max_page(html: &str) -> u32 {
    let re = regex::Regex::new(r"page=(\d+)").unwrap();
    let mut max = 1u32;
    for cap in re.captures_iter(html) {
        if let Ok(v) = cap[1].parse::<u32>() {
            if v > max && v < 10_000 {
                max = v;
            }
        }
    }
    max
}

/// 板块列表：兼容 forumlist 的 dl/dt 结构与 table 结构。
pub fn parse_boards(html: &str) -> Vec<Board> {
    let doc = Html::parse_document(html);
    let mut boards: Vec<Board> = vec![];
    let mut seen = std::collections::BTreeSet::new();

    let group_sel = sel("div#category_1, div[id^='category_']");
    let dt_sel = sel("dt, h2");
    let a_sel = sel("a");

    for group in doc.select(&group_sel) {
        // 分组名可能在前一个 h2 中，简化处理：取 group 自身的 id 顺序作为分组标签
        let group_name = group
            .value()
            .attr("id")
            .unwrap_or("")
            .replace("category_", "分组");
        for dt in group.select(&dt_sel) {
            for a in dt.select(&a_sel) {
                let href = a.value().attr("href").unwrap_or("");
                if !href.contains("forumdisplay.php") || href.contains("page=") {
                    continue;
                }
                let name = a.text().collect::<String>().trim().to_string();
                let name = name.replace('\n', "");
                if name.is_empty() || name.chars().all(|c| c.is_ascii_digit()) {
                    continue;
                }
                if let Some(fid) = extract_fid(href) {
                    if seen.insert(fid) {
                        boards.push(Board {
                            id: fid,
                            name,
                            group: group_name.clone(),
                        });
                    }
                }
            }
        }
    }

    if boards.is_empty() {
        // 退化路径：任何 forumdisplay.php?fid= 链接（排除分页链接，其文字是纯数字页码）
        for a in doc.select(&sel("a[href*='forumdisplay.php']")) {
            let href = a.value().attr("href").unwrap_or("");
            if href.contains("page=") {
                continue;
            }
            let name = a.text().collect::<String>().trim().replace('\n', "");
            if name.is_empty() || name.len() > 40 || name.chars().all(|c| c.is_ascii_digit()) {
                continue;
            }
            if let Some(fid) = extract_fid(href) {
                if seen.insert(fid) {
                    boards.push(Board {
                        id: fid,
                        name,
                        group: String::new(),
                    });
                }
            }
        }
    }
    boards.sort_by_key(|b| b.id);
    boards
}

/// 主题列表（forumdisplay.php）。返回主题与总页数。
pub fn parse_thread_list(
    html: &str,
    base_url: &str,
    board_id: u32,
    board_name: &str,
) -> (Vec<ThreadSummary>, u32) {
    let doc = Html::parse_document(html);
    let mut out: Vec<ThreadSummary> = vec![];
    let mut seen = std::collections::BTreeSet::new();

    let row_sel = sel("tbody[id^='normalthread_'], tbody[id^='stickthread_']");
    for row in doc.select(&row_sel) {
        let row_id = row.value().attr("id").unwrap_or("");
        let tid: u32 = row_id
            .split('_')
            .filter_map(|p| p.parse::<u32>().ok())
            .next()
            .unwrap_or(0);
        // 标题链接：跳过只有图标（文本为空）的链接与纯数字的翻页链接，取第一段有效标题
        let mut title = String::new();
        let mut href = String::new();
        for a in row.select(&sel("a.xst, span[id^='thread_'] a, a[href*='viewthread.php']")) {
            let txt = a.text().collect::<String>().trim().to_string();
            if txt.is_empty() || txt.chars().all(|c| c.is_ascii_digit()) {
                continue;
            }
            title = txt;
            href = a.value().attr("href").unwrap_or("").to_string();
            break;
        }
        if title.is_empty() {
            continue;
        }
        let tid = if tid > 0 {
            tid
        } else {
            match extract_tid(&href) {
                Some(t) => t,
                None => continue,
            }
        };
        if title.is_empty() || !seen.insert(tid) {
            continue;
        }
        let author = row
            .select(&sel("cite a"))
            .next()
            .map(|a| a.text().collect::<String>().trim().to_string())
            .unwrap_or_default();
        let num_texts: Vec<String> = row
            .select(&sel("td.num a, td.num"))
            .map(|td| td.text().collect::<String>())
            .collect();
        let replies = num_texts
            .first()
            .and_then(|t| t.trim().parse::<u32>().ok())
            .unwrap_or(0);
        let views = num_texts
            .get(1)
            .and_then(|t| t.trim().parse::<u32>().ok())
            .unwrap_or(0);
        let last_post = row
            .select(&sel("td.lastpost em, td.lastpost"))
            .next()
            .map(|e| e.text().collect::<String>().trim().replace('\n', " "))
            .unwrap_or_default();
        let digest = row.value().attr("id").unwrap_or("").contains("stickthread_")
            || row.select(&sel("img[src*='digest'], a[title*='精华']")).next().is_some();
        out.push(ThreadSummary {
            tid,
            title,
            author,
            replies,
            views,
            last_post,
            digest,
            board_id,
            board_name: board_name.to_string(),
        });
    }

    // 退化路径：直接按 viewthread.php?tid= 链接抓
    if out.is_empty() {
        for a in doc.select(&sel("a[href*='viewthread.php?tid=']")) {
            let href = a.value().attr("href").unwrap_or("");
            let title = a.text().collect::<String>().trim().to_string();
            // 中文标题按字符数判断长度，避免长中文标题被字节数误杀
            if title.is_empty()
                || title.chars().count() > 120
                || title.chars().all(|c| c.is_ascii_digit())
            {
                continue;
            }
            if let Some(tid) = extract_tid(href) {
                if seen.insert(tid) {
                    out.push(ThreadSummary {
                        tid,
                        title,
                        author: String::new(),
                        replies: 0,
                        views: 0,
                        last_post: String::new(),
                        digest: false,
                        board_id,
                        board_name: board_name.to_string(),
                    });
                }
            }
        }
    }
    let _ = base_url;
    let _ = max_page(html);
    (out, max_page(html))
}

/// 作者详细信息：用户组、等级，以及 Discuz 作者栏里成对的 dt/dd 资料项
/// （UID、帖子、积分、精华、阅读权限、注册时间、在线时间、最后登录、来自）。
pub fn parse_author_info(item: &scraper::ElementRef) -> Vec<(String, String)> {
    let mut pairs: Vec<(String, String)> = vec![];
    // 用户组：指向 grouppermission 的链接文本
    if let Some(a) = item.select(&sel("a[href*='grouppermission']")).next() {
        let v = text_of(&a);
        if !v.is_empty() && v.chars().count() <= 40 {
            pairs.push(("用户组".to_string(), v));
        }
    }
    // 等级：<img alt="Rank: 6">
    if let Some(img) = item.select(&sel("img[alt^='Rank']")).next() {
        if let Some(alt) = img.value().attr("alt") {
            let v = alt.trim_start_matches("Rank:").trim().to_string();
            if !v.is_empty() {
                pairs.push(("等级".to_string(), v));
            }
        }
    }
    // 资料项：dt 为名、dd 为值
    for dl in item.select(&sel("dl")) {
        let keys: Vec<String> = dl.select(&sel("dt")).map(|e| text_of(&e)).collect();
        let vals: Vec<String> = dl.select(&sel("dd")).map(|e| text_of(&e)).collect();
        for (k, v) in keys.iter().zip(vals.iter()) {
            let key = k
                .trim()
                .trim_end_matches(':')
                .trim_end_matches('：')
                .to_string();
            let val = v.trim().to_string();
            if key.is_empty() || val.is_empty() || val == "-" || val == "&nbsp;" {
                continue;
            }
            if pairs.iter().any(|(ek, _)| ek == &key) {
                continue;
            }
            pairs.push((key, val));
        }
    }
    // 固定展示顺序，未列出的项排在最后
    let order = [
        "UID",
        "用户组",
        "等级",
        "帖子",
        "积分",
        "精华",
        "阅读权限",
        "注册时间",
        "在线时间",
        "最后登录",
        "来自",
    ];
    pairs.sort_by_key(|(k, _)| order.iter().position(|o| o == k).unwrap_or(order.len()));
    pairs
}

fn text_of(el: &scraper::ElementRef) -> String {
    el.text()
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// 主题页楼层解析
pub fn parse_viewthread(html: &str, tid: u32) -> (Vec<Post>, u32, String) {
    let doc = Html::parse_document(html);
    let title = doc
        .select(&sel("h1, title"))
        .next()
        .map(|e| text_of(&e))
        .unwrap_or_default();
    let mut posts: Vec<Post> = vec![];
    let post_sel = sel("div[id^='post_']");
    let mut idx = 0usize;
    for item in doc.select(&post_sel) {
        idx += 1;
        let elem_id = item.value().attr("id").unwrap_or("").to_string();
        // 只处理真正的楼层容器（id 形如 post_1234567，排除 postmessage_ 等）
        if !elem_id
            .trim_start_matches("post_")
            .chars()
            .all(|c| c.is_ascii_digit())
        {
            continue;
        }
        let body_el = item
            .select(&sel("div.postmessage, td.t_msgfont, div[id^='postmessage_']"))
            .next();
        let body_raw = body_el
            .as_ref()
            .map(|e| e.inner_html())
            .unwrap_or_default();
        let (body_html, images) = normalize_body(&body_raw);

        let author = item
            .select(&sel("div.postauthor cite a, .postauthor a, .pi a"))
            .next()
            .map(|a| a.text().collect::<String>().trim().to_string())
            .unwrap_or_default();
        let uid = item
            .select(&sel("div.postauthor cite a, .postauthor a"))
            .next()
            .and_then(|a| a.value().attr("href").map(|h| h.to_string()))
            .and_then(|h| {
                let i = h.find("uid-")?;
                let rest = &h[i + 4..];
                let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
                Some(digits)
            })
            .unwrap_or_default();
        let posted_at = item
            .select(&sel("div.postact, .authorposton, em[id^='authorposton']"))
            .next()
            .map(|e| text_of(&e))
            .unwrap_or_default();
        let floor_text = item
            .select(&sel("strong[id^='postnum'], .postnum a, .postnum, strong"))
            .next()
            .map(|e| text_of(&e))
            .unwrap_or_default();
        let floor = parse_floor(&floor_text).unwrap_or(idx as u32);
        let avatar = item
            .select(&sel("div.avatar img, .postauthor img"))
            .next()
            .and_then(|img| img.value().attr("src").map(|s| s.to_string()));
        let quote = item
            .select(&sel("div.quote blockquote, div.quote, blockquote"))
            .next()
            .map(|e| text_of(&e))
            .filter(|s| !s.is_empty());
        let signature = item
            .select(&sel("div.signatures, div.signature, .signatures"))
            .next()
            .map(|e| text_of(&e))
            .filter(|s| !s.is_empty() && s != "签名");

        posts.push(Post {
            floor,
            author,
            uid,
            posted_at,
            body_html,
            images,
            quote,
            avatar,
            signature,
            is_op: floor == 1,
            author_info: parse_author_info(&item),
        });
    }
    let page_count = max_page(html);
    (posts, page_count, title)
}

fn parse_floor(text: &str) -> Option<u32> {
    let digits: String = text.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() {
        None
    } else {
        digits.parse().ok()
    }
}

/// 收藏页 / 我的回复页：都以 viewthread.php?tid= 链接为主，额外取作者与时间。
pub fn parse_generic_thread_rows(html: &str, board_name: &str) -> Vec<ThreadSummary> {
    let doc = Html::parse_document(html);
    let mut out = vec![];
    let mut seen = std::collections::BTreeSet::new();
    for a in doc.select(&sel("a[href*='viewthread.php']")) {
        let href = a.value().attr("href").unwrap_or("");
        let title = a.text().collect::<String>().trim().replace('\n', " ");
        if title.is_empty() || title.len() < 2 || title.len() > 120 {
            continue;
        }
        if let Some(tid) = extract_tid(href) {
            if seen.insert(tid) {
                out.push(ThreadSummary {
                    tid,
                    title,
                    author: String::new(),
                    replies: 0,
                    views: 0,
                    last_post: String::new(),
                    digest: false,
                    board_id: 0,
                    board_name: board_name.to_string(),
                });
            }
        }
    }
    out
}

/// 正文规范化：输出 XHTML 合法片段 + 图片 URL 列表（顺序与片段内 %IMGn% 占位一致）
pub fn normalize_body(fragment: &str) -> (String, Vec<String>) {
    if fragment.trim().is_empty() {
        return (String::new(), vec![]);
    }
    let mut src = fragment.to_string();

    // 1) 去掉脚本/样式/注释
    let script_re = regex::Regex::new(r"(?is)<script.*?</script>").unwrap();
    src = script_re.replace_all(&src, "").to_string();
    let style_re = regex::Regex::new(r"(?is)<style.*?</style>").unwrap();
    src = style_re.replace_all(&src, "").to_string();
    let comment_re = regex::Regex::new(r"(?s)<!--.*?-->").unwrap();
    src = comment_re.replace_all(&src, "").to_string();

    // 2) 图片先抽成占位符
    let img_re = regex::Regex::new(r#"(?is)<img[^>]*>"#).unwrap();
    // Discuz 附件图片真实地址在 file= 属性上，src 往往只是 images/common/none.gif 占位。
    let file_re = regex::Regex::new(r#"(?is)\bfile\s*=\s*["']([^"']+)["']"#).unwrap();
    let zoom_re = regex::Regex::new(r#"(?is)\bzoomfile\s*=\s*["']([^"']+)["']"#).unwrap();
    let src_re = regex::Regex::new(r#"(?is)(?:data-src|src)\s*=\s*["']([^"']+)["']"#).unwrap();
    let alt_re = regex::Regex::new(r#"(?is)alt\s*=\s*["']([^"']*)["']"#).unwrap();
    let mut images: Vec<String> = vec![];
    let mut alts: Vec<String> = vec![];
    let mut placeholders: Vec<String> = vec![];
    src = img_re
        .replace_all(&src, |caps: &regex::Captures| {
            let tag = &caps[0];
            let raw = file_re
                .captures(tag)
                .or_else(|| zoom_re.captures(tag))
                .or_else(|| src_re.captures(tag))
                .map(|c| c[1].trim().to_string())
                .unwrap_or_default();
            let alt = alt_re
                .captures(tag)
                .map(|c| c[1].trim().to_string())
                .unwrap_or_default();
            if raw.is_empty() {
                return String::new();
            }
            if is_decorative(&raw) {
                return String::new();
            }
            if is_emoticon(&raw) {
                // 表情图退化为 alt 文本
                return alt;
            }
            let idx = images.len();
            images.push(raw);
            alts.push(alt);
            placeholders.push(format!("%IMG{}%", idx));
            format!("%IMG{}%", idx)
        })
        .to_string();
    let _ = placeholders;

    // 3) 块级标签转段落分隔（\x01 为内部分段标记）
    let block_re = regex::Regex::new(
        r"(?is)</?(p|div|blockquote|li|tr|table|tbody|ul|ol|h[1-6]|dt|dd)[^>]*>",
    )
    .unwrap();
    src = block_re.replace_all(&src, "\n\x01").to_string();
    let br_re = regex::Regex::new(r"(?is)<br\s*/?>").unwrap();
    src = br_re.replace_all(&src, "\x01").to_string();

    // 4) 去掉剩余标签
    let tag_re = regex::Regex::new(r"(?is)<[^>]+>").unwrap();
    src = tag_re.replace_all(&src, "").to_string();

    // 5) 实体解码
    src = decode_entities(&src);

    // 6) 组装段落：段内混排的文本与图片占位逐个拆开，图片单独成段
    let img_ph = regex::Regex::new(r"%IMG(\d+)%").unwrap();
    let mut html_out = String::new();
    let push_text = |out: &mut String, raw: &str| {
        let text = raw.split_whitespace().collect::<Vec<_>>().join(" ");
        if !text.is_empty() {
            out.push_str(&format!("<p class=\"tx\">{}</p>\n", escape_text(&text)));
        }
    };
    for seg in src.split('\x01') {
        let mut rest = seg;
        loop {
            let caps = match img_ph.captures(rest) {
                Some(c) => c,
                None => {
                    push_text(&mut html_out, rest);
                    break;
                }
            };
            let whole = caps.get(0).unwrap();
            push_text(&mut html_out, &rest[..whole.start()]);
            let idx: usize = caps[1].parse().unwrap_or(usize::MAX);
            if idx < images.len() {
                let alt = escape_attr(alts.get(idx).cloned().unwrap_or_default().as_str());
                let p = if alt.is_empty() {
                    format!(
                        "<p class=\"tx img-p\"><img src=\"%IMG{}%\" alt=\"配图 {}\"/></p>\n",
                        idx,
                        idx + 1
                    )
                } else {
                    format!(
                        "<p class=\"tx img-p\"><img src=\"%IMG{}%\" alt=\"{}\"/></p>\n",
                        idx, alt
                    )
                };
                html_out.push_str(&p);
            } else {
                push_text(&mut html_out, whole.as_str());
            }
            rest = &rest[whole.end()..];
        }
    }
    (html_out.trim_start().to_string(), images)
}

pub fn is_emoticon(url: &str) -> bool {
    let u = url.to_lowercase();
    u.contains("smilies")
        || u.contains("/smile")
        || u.contains("static/image/smiley")
        || u.contains("emotion")
        || u.contains("e/gif")
}

/// 论坛装饰性小图（占位符、图标、等级星、默认头像等），不属于正文内容，直接丢弃。
pub fn is_decorative(url: &str) -> bool {
    let u = url.to_lowercase();
    const KEYS: [&str; 9] = [
        "images/common/none.gif",
        "images/common/",
        "images/default/attachimg.gif",
        "images/attachicons/",
        "images/default/star_level",
        "images/default/userinfo.gif",
        "images/default/forumlink.gif",
        "noavatar_",
        "images/default/qq.gif",
    ];
    if KEYS.iter().any(|k| u.contains(k)) {
        return true;
    }
    false
}

/// 从板块页 <title> 推断板块名。标题形如「板块名 -  4D4Y」或「子板块名 - 父板块名 -  4D4Y」，
/// 首段才是当前板块。
pub fn board_name_from_title(html: &str) -> String {
    title_parts(html).first().cloned().unwrap_or_default()
}

/// 从主题页 <title> 推断所属板块名。标题形如「主题标题 - 板块名 -  4D4Y」，
/// 去掉末尾站点名后，倒数第一段即板块名。
pub fn board_name_from_thread_title(html: &str) -> String {
    title_parts(html).last().cloned().unwrap_or_default()
}

fn title_parts(html: &str) -> Vec<String> {
    let doc = Html::parse_document(html);
    let title = doc
        .select(&sel("title"))
        .next()
        .map(|t| t.text().collect::<String>())
        .unwrap_or_default();
    let title = title.trim();
    if title.is_empty() {
        return vec![];
    }
    let mut parts: Vec<String> = title
        .split(" - ")
        .map(|p| p.trim().to_string())
        .filter(|p| !p.is_empty())
        .collect();
    // 末尾一般是站点名（如 4D4Y），去掉
    if parts.len() >= 2 {
        parts.pop();
    }
    parts
}

pub fn decode_entities(s: &str) -> String {
    let named = [
        ("&nbsp;", " "),
        ("&amp;", "&"),
        ("&lt;", "<"),
        ("&gt;", ">"),
        ("&quot;", "\""),
        ("&#39;", "'"),
        ("&apos;", "'"),
        ("&ldquo;", "“"),
        ("&rdquo;", "”"),
        ("&lsquo;", "‘"),
        ("&rsquo;", "’"),
        ("&hellip;", "…"),
        ("&mdash;", "—"),
        ("&middot;", "·"),
        ("&copy;", "©"),
        ("&reg;", "®"),
        ("&trade;", "™"),
        ("&emsp;", "　"),
        ("&ensp;", " "),
    ];
    let mut out = s.to_string();
    for (k, v) in named {
        out = out.replace(k, v);
    }
    let num_re = regex::Regex::new(r"&#(\d{1,7});").unwrap();
    out = num_re
        .replace_all(&out, |caps: &regex::Captures| {
            let v: u32 = caps[1].parse().unwrap_or(0);
            char::from_u32(v).map(|c| c.to_string()).unwrap_or_default()
        })
        .to_string();
    let hex_re = regex::Regex::new(r"&#[xX]([0-9a-fA-F]{1,6});").unwrap();
    out = hex_re
        .replace_all(&out, |caps: &regex::Captures| {
            let v = u32::from_str_radix(&caps[1], 16).unwrap_or(0);
            char::from_u32(v).map(|c| c.to_string()).unwrap_or_default()
        })
        .to_string();
    out
}

pub fn escape_text(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

pub fn escape_attr(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// 兜底修正 XHTML：把裸 `&` 与残缺实体（如 `&am`、`&amp` 缺分号）统一补成 `&amp;`
pub fn sanitize_xhtml(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 16);
    let mut i = 0usize;
    while i < s.len() {
        let c = s[i..].chars().next().unwrap();
        if c == '&' {
            let rest = &s[i + 1..];
            let end = rest
                .find(|ch: char| !(ch.is_ascii_alphanumeric() || ch == '#'))
                .unwrap_or(rest.len());
            let name = &rest[..end];
            let named = matches!(
                name,
                "amp"
                    | "lt"
                    | "gt"
                    | "quot"
                    | "apos"
                    | "nbsp"
                    | "hellip"
                    | "mdash"
                    | "ndash"
                    | "lsquo"
                    | "rsquo"
                    | "ldquo"
                    | "rdquo"
            );
            let numeric = name.len() > 1
                && name.starts_with('#')
                && (name[1..].chars().all(|ch| ch.is_ascii_digit())
                    || (name[1..].starts_with('x')
                        && name[2..].chars().all(|ch| ch.is_ascii_hexdigit())));
            let closed = rest[end..].starts_with(';');
            if (named || numeric) && closed {
                out.push('&');
            } else {
                out.push_str("&amp;");
            }
        } else if c.is_control()
            && c != '\t'
            && c != '\n'
            && c != '\r'
        {
            // 跳过 XML 非法控制字符（0x00-0x08、0x0B、0x0C、0x0E-0x1F）
        } else {
            out.push(c);
        }
        i += c.len_utf8();
    }
    out
}
