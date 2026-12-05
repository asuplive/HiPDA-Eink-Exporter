//! EPUB 3 打包：白底黑字、直线条、墨水屏友好（与安卓版 v4 样式一致）。

use std::collections::BTreeMap;
use std::fs::File;
use std::io::Write;
use std::path::Path;

use anyhow::{Context, Result};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

pub const VERSION: &str = "4.0";

/// 墨水屏 v4 样式：白底黑字、直线条、圆角楼层、行内小头像、首行缩进两字。
pub const CSS: &str = r#"@charset "utf-8";

html, body {
  background: #ffffff;
  color: #000000;
}
body {
  margin: 0 0.6em;
  padding: 0;
  font-family: "Noto Serif CJK SC", "Source Han Serif SC", "Songti SC", serif;
  font-size: 112%;
  line-height: 1.62;
  text-align: justify;
}
h1.book-title {
  font-size: 1.62em;
  line-height: 1.4;
  margin: 1.4em 0 0.9em;
  padding-bottom: 0.4em;
  border-bottom: 2px solid #000000;
  text-align: left;
}
h1.thread-title {
  font-size: 1.24em;
  line-height: 1.45;
  margin: 0 0 0.7em;
  padding-bottom: 0.35em;
  border-bottom: 1px solid #000000;
}
div.cover-meta {
  border: 1px solid #000000;
  padding: 0.7em 0.8em;
  margin: 0.9em 0 1.2em;
  font-size: 0.86em;
}
div.cover-meta p {
  margin: 0.22em 0;
  text-indent: 0;
  line-height: 1.5;
}
div.thread-head {
  margin: 0 0 0.8em;
}
div.post {
  border: 1px solid #000000;
  border-radius: 8px;
  padding: 0.6em 0.7em 0.55em;
  margin: 0.85em 0;
  page-break-inside: avoid;
}
p.post-head {
  border-bottom: 1px dotted #000000;
  padding-bottom: 0.32em;
  margin: 0 0 0.5em;
  text-indent: 0;
  font-size: 0.92em;
  line-height: 1.5;
}
img.av {
  width: 1.7em;
  height: 1.7em;
  border: 1px solid #000000;
  border-radius: 50%;
  margin-right: 0.4em;
  vertical-align: middle;
}
span.floor {
  display: inline-block;
  min-width: 2.4em;
  border: 1px solid #000000;
  text-align: center;
  font-size: 0.78em;
  padding: 0 0.25em;
  margin-right: 0.4em;
  vertical-align: middle;
}
span.author {
  font-weight: bold;
  margin-right: 0.35em;
}
p.author-info {
  font-size: 0.78em;
  text-indent: 0;
  margin: 0.2em 0 0.45em;
  line-height: 1.5;
}
p.author-detail {
  font-size: 0.72em;
  text-indent: 0;
  margin: -0.2em 0 0.5em;
  line-height: 1.45;
  color: #333333;
  border-bottom: 1px dotted #999999;
  padding-bottom: 0.3em;
}
p.tx {
  text-indent: 2em;
  margin: 0.28em 0;
  line-height: 1.62;
}
p.tx.img-p {
  text-indent: 0;
  text-align: center;
  margin: 0.5em 0;
}
p.tx.img-p img {
  max-width: 100%;
  height: auto;
}
div.quote {
  border-left: 1px solid #000000;
  padding: 0.15em 0 0.15em 0.6em;
  margin: 0.4em 0;
  font-size: 0.9em;
  line-height: 1.5;
}
div.quote blockquote {
  margin: 0;
  padding: 0;
}
div.sig {
  border-top: 1px dotted #000000;
  margin-top: 0.55em;
  padding-top: 0.3em;
  font-size: 0.78em;
  line-height: 1.45;
}
span.miss {
  display: block;
  text-indent: 0;
  text-align: center;
  font-size: 0.82em;
  border: 1px dashed #000000;
  padding: 0.3em 0.5em;
  margin: 0.45em 0;
}
p.toc-line {
  text-indent: 0;
  margin: 0.35em 0;
  line-height: 1.5;
}
p.empty-tip {
  text-indent: 2em;
  margin: 0.6em 0;
}
hr.sep {
  border: 0;
  border-top: 1px solid #000000;
  margin: 0.9em 0;
}
"#;

pub struct MediaItem {
    pub file_name: String,
    pub bytes: Vec<u8>,
}

pub struct Chapter {
    /// 章节文件名（不含目录），如 thread_123.xhtml
    pub file_name: String,
    pub id: String,
    pub title: String,
    /// 完整的 XHTML 文档字符串
    pub xhtml: String,
    /// 章节内引用的图片 zip 路径（如 images/img_0001.jpg）
    pub media_paths: Vec<String>,
}

pub struct BookMeta {
    pub title: String,
    pub author: String,
    pub source_label: String,
    pub site_label: String,
    pub created: String,
    pub thread_count: usize,
    pub post_count: usize,
    pub image_count: usize,
}

pub fn xhtml_shell(title: &str, body: &str) -> String {
    xhtml_shell_with_css(title, body, "../style.css")
}

/// 生成 XHTML 外壳；`css_href` 需按文件所在目录给出相对路径
pub fn xhtml_shell_with_css(title: &str, body: &str, css_href: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<!DOCTYPE html>
<html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops" xml:lang="zh-CN" lang="zh-CN">
<head>
<meta charset="utf-8"/>
<title>{}</title>
<link rel="stylesheet" type="text/css" href="{}"/>
</head>
<body>
{}
</body>
</html>
"#,
        crate::parse::escape_text(title),
        css_href,
        body
    )
}

pub fn cover_xhtml(meta: &BookMeta) -> String {
    let body = format!(
        r#"<h1 class="book-title">{}</h1>
<div class="cover-meta">
<p>站点：{}</p>
<p>来源：{}</p>
<p>主题：{} 个 · 楼层：{} 层 · 图片：{} 张</p>
<p>生成时间：{}</p>
<p>排版：墨水屏友好 · 白底黑字 · 直线条（样式 v{}）</p>
</div>
<p class="toc-line">本书由 Windows 版「墨水屏论坛下载器」生成，按主题分章，每章一帖楼层的原始讨论顺序保留。</p>
"#,
        crate::parse::escape_text(&meta.title),
        crate::parse::escape_text(&meta.site_label),
        crate::parse::escape_text(&meta.source_label),
        meta.thread_count,
        meta.post_count,
        meta.image_count,
        crate::parse::escape_text(&meta.created),
        VERSION
    );
    xhtml_shell_with_css("封面", &body, "style.css")
}

fn media_type(file_name: &str) -> &'static str {
    let lower = file_name.to_lowercase();
    if lower.ends_with(".png") {
        "image/png"
    } else if lower.ends_with(".gif") {
        "image/gif"
    } else if lower.ends_with(".webp") {
        "image/webp"
    } else if lower.ends_with(".bmp") {
        "image/bmp"
    } else if lower.ends_with(".svg") {
        "image/svg+xml"
    } else {
        "image/jpeg"
    }
}

fn content_opf(meta: &BookMeta, chapters: &[Chapter], media: &[MediaItem], bookid: &str) -> String {
    let mut manifest = String::new();
    manifest.push_str("    <item id=\"nav\" href=\"nav.xhtml\" media-type=\"application/xhtml+xml\" properties=\"nav\"/>\n");
    manifest.push_str("    <item id=\"ncx\" href=\"toc.ncx\" media-type=\"application/x-dtbncx+xml\"/>\n");
    manifest.push_str("    <item id=\"css\" href=\"style.css\" media-type=\"text/css\"/>\n");
    manifest.push_str("    <item id=\"cover\" href=\"cover.xhtml\" media-type=\"application/xhtml+xml\"/>\n");
    for ch in chapters {
        manifest.push_str(&format!(
            "    <item id=\"{}\" href=\"text/{}\" media-type=\"application/xhtml+xml\"/>\n",
            ch.id,
            crate::parse::escape_attr(&ch.file_name)
        ));
    }
    for (idx, m) in media.iter().enumerate() {
        manifest.push_str(&format!(
            "    <item id=\"img{}\" href=\"{}\" media-type=\"{}\"/>\n",
            idx + 1,
            crate::parse::escape_attr(&m.file_name),
            media_type(&m.file_name)
        ));
    }
    let mut spine = String::new();
    spine.push_str("    <itemref idref=\"cover\"/>\n");
    spine.push_str("    <itemref idref=\"nav\"/>\n");
    for ch in chapters {
        spine.push_str(&format!("    <itemref idref=\"{}\"/>\n", ch.id));
    }
    format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="bookid" xml:lang="zh-CN">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:opf="http://www.idpf.org/2007/opf">
    <dc:identifier id="bookid">{}</dc:identifier>
    <dc:title>{}</dc:title>
    <dc:creator>{}</dc:creator>
    <dc:language>zh-CN</dc:language>
    <dc:date>{}</dc:date>
    <dc:description>{}</dc:description>
    <meta property="dcterms:modified">{}</meta>
  </metadata>
  <manifest>
{}  </manifest>
  <spine toc="ncx">
{}  </spine>
</package>
"#,
        bookid,
        crate::parse::escape_text(&meta.title),
        crate::parse::escape_text(&meta.author),
        meta.created.replace(' ', "T") + "Z",
        crate::parse::escape_text(&format!(
            "{} · {} 个主题 / {} 层楼 / {} 张图片",
            meta.source_label, meta.thread_count, meta.post_count, meta.image_count
        )),
        meta.created.replace(' ', "T") + "Z",
        manifest,
        spine
    )
}

fn toc_ncx(meta: &BookMeta, chapters: &[Chapter], bookid: &str) -> String {
    let mut points = String::new();
    points.push_str(&format!(
        "    <navPoint id=\"navpoint-cover\" playOrder=\"1\"><navLabel><text>封面</text></navLabel><content src=\"cover.xhtml\"/></navPoint>\n"
    ));
    for (idx, ch) in chapters.iter().enumerate() {
        points.push_str(&format!(
            "    <navPoint id=\"navpoint-{}\" playOrder=\"{}\"><navLabel><text>{}</text></navLabel><content src=\"text/{}\"/></navPoint>\n",
            idx + 2,
            idx + 2,
            crate::parse::escape_text(&ch.title),
            crate::parse::escape_attr(&ch.file_name)
        ));
    }
    format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<ncx xmlns="http://www.daisy.org/z3986/2005/ncx/" version="2005-1" xml:lang="zh-CN">
  <head>
    <meta name="dtb:uid" content="{}"/>
    <meta name="dtb:depth" content="1"/>
    <meta name="dtb:totalPageCount" content="0"/>
    <meta name="dtb:maxPageNumber" content="0"/>
  </head>
  <docTitle><text>{}</text></docTitle>
  <navMap>
{}  </navMap>
</ncx>
"#,
        bookid,
        crate::parse::escape_text(&meta.title),
        points
    )
}

fn nav_xhtml(meta: &BookMeta, chapters: &[Chapter]) -> String {
    let mut items = String::new();
    items.push_str("      <li><a href=\"cover.xhtml\">封面</a></li>\n");
    for ch in chapters {
        items.push_str(&format!(
            "      <li><a href=\"text/{}\">{}</a></li>\n",
            crate::parse::escape_attr(&ch.file_name),
            crate::parse::escape_text(&ch.title)
        ));
    }
    let body = format!(
        r#"<nav epub:type="toc" id="toc">
    <h1 class="book-title">{}</h1>
    <ol>
{}    </ol>
</nav>
"#,
        crate::parse::escape_text(&meta.title),
        items
    );
    xhtml_shell_with_css("目录", &body, "style.css")
}

pub struct EpubResult {
    pub path: String,
    pub size_bytes: u64,
    pub chapter_count: usize,
    pub media_count: usize,
}

/// 写出 EPUB：mimetype 必须是第一个条目且不压缩。
pub fn write_epub(
    path: &Path,
    meta: &BookMeta,
    chapters: &[Chapter],
    media: &[MediaItem],
) -> Result<EpubResult> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("创建输出目录失败：{}", parent.display()))?;
    }
    let file = File::create(path).with_context(|| format!("创建文件失败：{}", path.display()))?;
    let mut zip = ZipWriter::new(file);
    let bookid = format!("urn:uuid:{}", pseudo_uuid());

    let stored = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Stored)
        .unix_permissions(0o644);
    zip.start_file("mimetype", stored)?;
    zip.write_all(b"application/epub+zip")?;

    let deflated = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Deflated)
        .unix_permissions(0o644);

    zip.start_file("META-INF/container.xml", deflated)?;
    zip.write_all(
        br#"<?xml version="1.0" encoding="utf-8"?>
<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
  <rootfiles>
    <rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/>
  </rootfiles>
</container>
"#,
    )?;

    zip.start_file("OEBPS/content.opf", deflated)?;
    zip.write_all(content_opf(meta, chapters, media, &bookid).as_bytes())?;

    zip.start_file("OEBPS/toc.ncx", deflated)?;
    zip.write_all(toc_ncx(meta, chapters, &bookid).as_bytes())?;

    zip.start_file("OEBPS/nav.xhtml", deflated)?;
    zip.write_all(crate::parse::sanitize_xhtml(&nav_xhtml(meta, chapters)).as_bytes())?;

    zip.start_file("OEBPS/style.css", deflated)?;
    zip.write_all(CSS.as_bytes())?;

    zip.start_file("OEBPS/cover.xhtml", deflated)?;
    zip.write_all(crate::parse::sanitize_xhtml(&cover_xhtml(meta)).as_bytes())?;

    for ch in chapters {
        zip.start_file(format!("OEBPS/text/{}", ch.file_name), deflated)?;
        zip.write_all(crate::parse::sanitize_xhtml(&ch.xhtml).as_bytes())?;
    }
    for m in media {
        zip.start_file(format!("OEBPS/{}", m.file_name), deflated)?;
        zip.write_all(&m.bytes)?;
    }
    zip.finish()?;

    let size = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    Ok(EpubResult {
        path: path.display().to_string(),
        size_bytes: size,
        chapter_count: chapters.len(),
        media_count: media.len(),
    })
}

fn pseudo_uuid() -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let pid = std::process::id() as u128;
    let mixed = now.wrapping_mul(6364136223846793005).wrapping_add(pid);
    let hex = format!("{:032x}", mixed);
    format!(
        "{}-{}-{}-{}-{}",
        &hex[0..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..32]
    )
}

/// 生成安全的文件名（去掉 Windows 非法字符，控制长度）
pub fn safe_file_name(title: &str, fallback: &str) -> String {
    let mut cleaned: String = title
        .chars()
        .map(|c| match c {
            '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => ' ',
            '\r' | '\n' | '\t' => ' ',
            _ => c,
        })
        .collect();
    cleaned = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    while cleaned.contains("  ") {
        cleaned = cleaned.replace("  ", " ");
    }
    let trimmed = cleaned.trim_matches(|c| c == '.' || c == ' ');
    let mut out: String = trimmed.chars().take(80).collect();
    if out.trim().is_empty() {
        out = fallback.to_string();
    }
    out.trim().to_string()
}

/// 默认书名：来源 + 日期
pub fn default_book_title(source_label: &str) -> String {
    format!(
        "HiPDA-{}-{}",
        source_label,
        chrono::Local::now().format("%Y%m%d-%H%M")
    )
}

pub struct ZipCheck {
    pub ok: bool,
    pub message: String,
    pub first_entry: String,
    pub entry_count: usize,
}

/// 自检：mimetype 必须是第一个条目且 stored
pub fn verify_epub(path: &Path) -> Result<ZipCheck> {
    let file = File::open(path).with_context(|| format!("打开失败：{}", path.display()))?;
    let mut archive = zip::ZipArchive::new(file).with_context(|| "不是有效 zip")?;
    let count = archive.len();
    let mut first_entry = String::new();
    let mut first_stored = false;
    let mut mimetype_ok = false;
    for i in 0..count {
        let entry = archive.by_index(i)?;
        let name = entry.name().to_string();
        if i == 0 {
            first_entry = name.clone();
            first_stored = entry.compression() == CompressionMethod::Stored;
        }
        if name == "mimetype" {
            let method = entry.compression();
            mimetype_ok = method == CompressionMethod::Stored;
        }
    }
    if first_entry != "mimetype" {
        return Ok(ZipCheck {
            ok: false,
            message: format!("第一个条目是 {}，应为 mimetype", first_entry),
            first_entry,
            entry_count: count,
        });
    }
    if !first_stored {
        return Ok(ZipCheck {
            ok: false,
            message: "mimetype 未按 store 方式写入".to_string(),
            first_entry,
            entry_count: count,
        });
    }
    let mut required = vec![
        "META-INF/container.xml",
        "OEBPS/content.opf",
        "OEBPS/style.css",
        "OEBPS/toc.ncx",
        "OEBPS/nav.xhtml",
        "OEBPS/cover.xhtml",
    ];
    let mut missing = vec![];
    let names: Vec<String> = (0..count)
        .filter_map(|i| archive.by_index(i).ok().map(|e| e.name().to_string()))
        .collect();
    for r in required.drain(..) {
        if !names.iter().any(|n| n == r) {
            missing.push(r);
        }
    }
    if !missing.is_empty() {
        return Ok(ZipCheck {
            ok: false,
            message: format!("缺少必需文件：{}", missing.join(", ")),
            first_entry,
            entry_count: count,
        });
    }
    if !mimetype_ok {
        return Ok(ZipCheck {
            ok: false,
            message: "mimetype 压缩方式异常".to_string(),
            first_entry,
            entry_count: count,
        });
    }
    Ok(ZipCheck {
        ok: true,
        message: "EPUB 结构合法（mimetype 首位且未压缩）".to_string(),
        first_entry,
        entry_count: count,
    })
}

/// 读取 EPUB 内某条目文本（测试与检查用）
pub fn read_entry(path: &Path, entry: &str) -> Result<String> {
    let file = File::open(path)?;
    let mut archive = zip::ZipArchive::new(file)?;
    let mut f = archive.by_name(entry)?;
    let mut s = String::new();
    std::io::Read::read_to_string(&mut f, &mut s)?;
    Ok(s)
}

pub fn entry_names(path: &Path) -> Result<Vec<String>> {
    let file = File::open(path)?;
    let mut archive = zip::ZipArchive::new(file)?;
    let mut out = vec![];
    for i in 0..archive.len() {
        out.push(archive.by_index(i)?.name().to_string());
    }
    Ok(out)
}

pub fn media_map(media: &[MediaItem]) -> BTreeMap<String, usize> {
    media
        .iter()
        .enumerate()
        .map(|(i, m)| (m.file_name.clone(), i))
        .collect()
}
