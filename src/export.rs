//! 导出编排：抓取主题 → 组装章节 → 下载图片 → 写 EPUB → 记录产物。

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::Instant;

use anyhow::{Context, Result};

use crate::epub::{Chapter, EpubResult, MediaItem};
use crate::fetch::Fetcher;
use crate::images::{self, DownloadResult};
use crate::model::{ExportRecord, ThreadContent, ThreadSummary};
use crate::progress::{self, ThreadProgress};
use crate::store;

pub struct ExportOptions {
    pub output_dir: PathBuf,
    pub file_name: String,
    pub include_images: bool,
    pub include_avatars: bool,
    /// 导出作者详细信息（用户组 / 等级 / UID / 帖子 / 积分 / 精华 / 注册时间 / 在线时间 / 来自）
    pub include_author_detail: bool,
    pub concurrency: usize,
    pub max_pages_per_thread: u32,
}

pub struct ExportOutcome {
    pub epub: EpubResult,
    pub threads_done: usize,
    pub threads_failed: Vec<(u32, String, String)>,
    pub posts: usize,
    pub images_ok: usize,
    pub images_failed: usize,
    pub failures: Vec<(String, String)>,
    pub seconds: f64,
    pub bytes: u64,
}

pub fn export(
    fetcher: &Fetcher,
    targets: &[ThreadSummary],
    source_label: &str,
    site_label: &str,
    opts: &ExportOptions,
) -> Result<ExportOutcome> {
    let started = Instant::now();
    progress::reset_images();
    let mut prog = ThreadProgress::new(targets.len());
    let mut contents: Vec<ThreadContent> = vec![];
    let mut failed: Vec<(u32, String, String)> = vec![];

    for (idx, t) in targets.iter().enumerate() {
        prog.begin(idx, &t.title);
        let t0 = Instant::now();
        match fetcher.thread(t.tid, opts.max_pages_per_thread) {
            Ok(mut content) => {
                if content.posts.is_empty() {
                    let err = content
                        .error
                        .clone()
                        .unwrap_or_else(|| "无楼层数据".to_string());
                    progress::step(&format!("    跳过：主题 {} 没有楼层（{}）", t.tid, err));
                    failed.push((t.tid, t.title.clone(), err));
                    // 没有楼层的主题不写空章节，避免污染目录；失败原因在汇总里列出
                    prog.finish_thread(0, 0, t0.elapsed().as_secs_f64());
                    continue;
                }
                if content.title.trim().is_empty() {
                    content.title = t.title.clone();
                }
                if content.board_name.trim().is_empty() {
                    content.board_name = t.board_name.clone();
                }
                let posts = content.posts.len();
                // 关闭图片导出时不计正文图片数，避免与“0 图”结果不一致
                let imgs = if opts.include_images {
                    content.image_count()
                } else {
                    0
                };
                contents.push(content);
                prog.finish_thread(posts, imgs, t0.elapsed().as_secs_f64());
            }
            Err(e) => {
                let msg = format!("{}", e);
                failed.push((t.tid, t.title.clone(), msg.clone()));
                prog.finish_thread(0, 0, t0.elapsed().as_secs_f64());
                progress::step(&format!("    抓取失败：{}", msg));
            }
        }
    }

    // 收集图片任务
    let mut body_urls: Vec<(String, String)> = vec![];
    let mut avatar_urls: Vec<(String, String)> = vec![];
    if opts.include_images {
        for c in &contents {
            for p in &c.posts {
                for img in &p.images {
                    body_urls.push((img.clone(), c.url.clone()));
                }
            }
        }
    }
    if opts.include_avatars {
        for c in &contents {
            for p in &c.posts {
                if let Some(av) = &p.avatar {
                    avatar_urls.push((av.clone(), c.url.clone()));
                }
            }
        }
    }
    dedup(&mut body_urls);
    dedup(&mut avatar_urls);

    let mut media: Vec<MediaItem> = vec![];
    let mut body_map: BTreeMap<String, String> = BTreeMap::new();
    let mut avatar_map: BTreeMap<String, String> = BTreeMap::new();
    let mut fail_reason: BTreeMap<String, String> = BTreeMap::new();
    let mut images_ok = 0usize;
    let mut images_failed = 0usize;
    let mut failures: Vec<(String, String)> = vec![];

    if !body_urls.is_empty() {
        progress::step(&format!("\n下载正文图片：共 {} 张", body_urls.len()));
        let res = images::download_all(fetcher, &body_urls, opts.concurrency, false);
        absorb(
            res,
            "img",
            &mut media,
            &mut body_map,
            &mut fail_reason,
            &mut images_ok,
            &mut images_failed,
            &mut failures,
        );
    }
    if !avatar_urls.is_empty() {
        progress::step(&format!("\n下载头像：共 {} 张", avatar_urls.len()));
        let res = images::download_all(fetcher, &avatar_urls, opts.concurrency, true);
        absorb(
            res,
            "av",
            &mut media,
            &mut avatar_map,
            &mut fail_reason,
            &mut images_ok,
            &mut images_failed,
            &mut failures,
        );
    }

    // 组装章节
    let mut chapters: Vec<Chapter> = vec![];
    let mut total_posts = 0usize;
    for (idx, c) in contents.iter().enumerate() {
        let body = render_thread_full(
            c,
            &body_map,
            &avatar_map,
            &fail_reason,
            opts.include_images,
            opts.include_author_detail,
        );
        let title = if c.title.trim().is_empty() {
            format!("主题 {}", c.tid)
        } else {
            c.title.clone()
        };
        chapters.push(Chapter {
            file_name: format!("thread_{:04}_{}.xhtml", idx + 1, c.tid),
            id: format!("ch{:04}", idx + 1),
            title: progress::truncate(&title, 60),
            xhtml: crate::epub::xhtml_shell(&title, &body),
            media_paths: c
                .posts
                .iter()
                .flat_map(|p| p.images.iter().cloned())
                .collect(),
        });
        total_posts += c.posts.len();
    }

    if chapters.is_empty() {
        anyhow::bail!("没有任何主题抓取成功，未生成 EPUB");
    }

    let book_title = if opts.file_name.trim().is_empty() {
        crate::epub::default_book_title(source_label)
    } else {
        opts.file_name.trim().trim_end_matches(".epub").to_string()
    };
    let safe = crate::epub::safe_file_name(&book_title, "HiPDA-Eink");
    let path = opts.output_dir.join(format!("{}.epub", safe));

    let meta = crate::epub::BookMeta {
        title: book_title.clone(),
        author: "HiPDA 论坛".to_string(),
        source_label: source_label.to_string(),
        site_label: site_label.to_string(),
        created: store::now_stamp(),
        thread_count: chapters.len(),
        post_count: total_posts,
        image_count: media.len(),
    };
    let epub = crate::epub::write_epub(&path, &meta, &chapters, &media)
        .with_context(|| format!("写出 EPUB 失败：{}", path.display()))?;

    let seconds = started.elapsed().as_secs_f64();
    let record = ExportRecord {
        name: format!("{}.epub", safe),
        path: path.display().to_string(),
        size_bytes: epub.size_bytes,
        time_millis: store::now_millis(),
        threads: chapters.len(),
        posts: total_posts,
        images: media.len(),
    };
    let _ = store::add_record(record);

    Ok(ExportOutcome {
        epub,
        threads_done: chapters.len(),
        threads_failed: failed,
        posts: total_posts,
        images_ok,
        images_failed,
        failures,
        seconds,
        bytes: meta.image_count as u64,
    })
}

fn dedup(list: &mut Vec<(String, String)>) {
    let mut seen = std::collections::BTreeSet::new();
    list.retain(|(u, _)| seen.insert(u.clone()));
}

#[allow(clippy::too_many_arguments)]
fn absorb(
    res: DownloadResult,
    prefix: &str,
    media: &mut Vec<MediaItem>,
    map: &mut BTreeMap<String, String>,
    fail_reason: &mut BTreeMap<String, String>,
    images_ok: &mut usize,
    images_failed: &mut usize,
    failures: &mut Vec<(String, String)>,
) {
    let assets = res.assets;
    for (url, asset) in assets {
        let seq = map.len() + 1;
        let file_name = format!("images/{}_{:04}.{}", prefix, seq, asset.ext);
        map.insert(url.clone(), file_name.clone());
        media.push(MediaItem {
            file_name,
            bytes: asset.bytes,
        });
        *images_ok += 1;
    }
    for (url, reason) in res.stats.failures {
        if map.contains_key(&url) {
            continue;
        }
        *images_failed += 1;
        fail_reason.insert(url.clone(), reason.clone());
        failures.push((url, reason));
    }
}

pub fn render_thread(
    c: &ThreadContent,
    body_map: &BTreeMap<String, String>,
    avatar_map: &BTreeMap<String, String>,
    fail_reason: &BTreeMap<String, String>,
) -> String {
    render_thread_ex(c, body_map, avatar_map, fail_reason, true)
}

/// `images_included=false` 时正文图片位显示「图片未导出」，而不是误报下载失败。
pub fn render_thread_ex(
    c: &ThreadContent,
    body_map: &BTreeMap<String, String>,
    avatar_map: &BTreeMap<String, String>,
    fail_reason: &BTreeMap<String, String>,
    images_included: bool,
) -> String {
    render_thread_full(c, body_map, avatar_map, fail_reason, images_included, true)
}

/// 渲染单个主题章节；`author_detail` 控制是否输出作者详细信息行。
pub fn render_thread_full(
    c: &ThreadContent,
    body_map: &BTreeMap<String, String>,
    avatar_map: &BTreeMap<String, String>,
    fail_reason: &BTreeMap<String, String>,
    images_included: bool,
    author_detail: bool,
) -> String {
    let mut out = String::new();
    out.push_str(&format!(
        "<h1 class=\"thread-title\">{}</h1>\n",
        crate::parse::escape_text(&c.title)
    ));
    let mut head = String::new();
    if !c.board_name.trim().is_empty() {
        head.push_str(&format!("板块：{} · ", crate::parse::escape_text(&c.board_name)));
    }
    head.push_str(&format!(
        "楼层：{} · 页数：{}",
        c.posts.len(),
        c.page_count.max(1)
    ));
    out.push_str(&format!(
        "<div class=\"thread-head\"><p class=\"toc-line\">{}</p></div>\n",
        head
    ));
    if let Some(err) = &c.error {
        out.push_str(&format!(
            "<p class=\"miss\">抓取提示：{}</p>\n",
            crate::parse::escape_text(err)
        ));
    }

    for p in &c.posts {
        out.push_str("<div class=\"post\">\n");
        let head_line = format!(
            "<p class=\"post-head\">{}<span class=\"floor\">{}楼</span><span class=\"author\">{}</span></p>\n",
            match &p.avatar {
                Some(url) if avatar_map.contains_key(url) => format!(
                    "<img class=\"av\" src=\"../{}\" alt=\"\"/>",
                    avatar_map.get(url).cloned().unwrap_or_default()
                ),
                _ => String::new(),
            },
            p.floor,
            crate::parse::escape_text(&p.author)
        );
        out.push_str(&head_line);
        let mut info = String::new();
        if !p.posted_at.trim().is_empty() {
            let stamp = p.posted_at.trim();
            if stamp.starts_with("发表于") {
                info.push_str(&crate::parse::escape_text(stamp));
            } else {
                info.push_str(&format!("发表于 {}", crate::parse::escape_text(stamp)));
            }
        }
        if p.is_op {
            if !info.is_empty() {
                info.push_str(" · ");
            }
            info.push_str("楼主");
        }
        if !info.is_empty() {
            out.push_str(&format!("<p class=\"author-info\">{}</p>\n", info));
        }
        if author_detail && !p.author_info.is_empty() {
            let detail = p
                .author_info
                .iter()
                .map(|(k, v)| {
                    format!(
                        "{} {}",
                        crate::parse::escape_text(k),
                        crate::parse::escape_text(v)
                    )
                })
                .collect::<Vec<_>>()
                .join(" · ");
            if !detail.trim().is_empty() {
                out.push_str(&format!("<p class=\"author-detail\">{}</p>\n", detail));
            }
        }
        if let Some(quote) = &p.quote {
            let q = crate::parse::decode_entities(quote);
            if !q.trim().is_empty() {
                out.push_str(&format!(
                    "<div class=\"quote\"><blockquote>{}</blockquote></div>\n",
                    crate::parse::escape_text(&q)
                ));
            }
        }
        out.push_str(&resolve_images(
            &p.body_html,
            &p.images,
            body_map,
            fail_reason,
            images_included,
        ));
        if let Some(sig) = &p.signature {
            let s = crate::parse::decode_entities(sig);
            if !s.trim().is_empty() {
                out.push_str(&format!(
                    "<div class=\"sig\">{}</div>\n",
                    crate::parse::escape_text(&s)
                ));
            }
        }
        out.push_str("</div>\n");
    }
    out
}

/// 把正文里的 `%IMGn%` 占位替换为实际图片路径；下载失败则替换为带原因的占位段落。
fn resolve_images(
    html: &str,
    images: &[String],
    body_map: &BTreeMap<String, String>,
    fail_reason: &BTreeMap<String, String>,
    images_included: bool,
) -> String {
    let mut out = html.to_string();
    for (idx, url) in images.iter().enumerate() {
        let ph = format!("%IMG{}%", idx);
        let pattern = format!("<img src=\"{}\"[^>]*/>", regex::escape(&ph));
        let re = match regex::Regex::new(&pattern) {
            Ok(r) => r,
            Err(_) => continue,
        };
        match body_map.get(url) {
            Some(path) => {
                let rep = format!("<img src=\"../{}\" alt=\"\"/>", path);
                out = re.replace_all(&out, regex::NoExpand(&rep)).to_string();
            }
            None => {
                let rep = if images_included {
                    let reason = fail_reason
                        .get(url)
                        .cloned()
                        .unwrap_or_else(|| "未下载".to_string());
                    format!(
                        "<span class=\"miss\">[图片未下载：{}]</span>",
                        crate::parse::escape_text(&reason)
                    )
                } else {
                    "<span class=\"miss\">[图片未导出]</span>".to_string()
                };
                out = re.replace_all(&out, regex::NoExpand(&rep)).to_string();
            }
        }
    }
    out
}
