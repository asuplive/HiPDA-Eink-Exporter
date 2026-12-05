//! 图片下载：候选 URL、referer、大小限制、并发与失败占位。

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use crate::fetch::Fetcher;

pub const MIN_BYTES: usize = 128;
pub const MAX_BYTES: usize = 12 * 1024 * 1024;

#[derive(Debug, Clone, Default)]
pub struct DownloadStats {
    pub ok: usize,
    pub failed: usize,
    pub too_small: usize,
    pub total_bytes: u64,
    pub failures: Vec<(String, String)>,
}

pub struct ImageAsset {
    pub ext: String,
    pub bytes: Vec<u8>,
}

/// 生成候选 URL：处理 attachments 路径差、attachment.php 与 forum.php 的差异、协议差。
pub fn candidate_urls(url: &str) -> Vec<String> {
    let mut out: Vec<String> = vec![url.to_string()];
    let push = |list: &mut Vec<String>, s: String| {
        if !list.contains(&s) {
            list.push(s);
        }
    };

    if url.contains("/forum/attachments/") {
        push(&mut out, url.replace("/forum/attachments/", "/attachments/"));
    }
    if url.contains("/attachments/") && !url.contains("/forum/attachments/") {
        push(&mut out, url.replace("/attachments/", "/forum/attachments/"));
    }
    if url.contains("attachment.php?aid=") {
        push(
            &mut out,
            url.replace("attachment.php?aid=", "forum.php?mod=attachment&aid="),
        );
    }
    if url.contains("forum.php?mod=attachment&aid=") {
        push(
            &mut out,
            url.replace("forum.php?mod=attachment&aid=", "attachment.php?aid="),
        );
    }
    if url.starts_with("https://") {
        push(&mut out, url.replacen("https://", "http://", 1));
    } else if url.starts_with("http://") {
        push(&mut out, url.replacen("http://", "https://", 1));
    }
    out
}

/// 头像候选：优先小尺寸
pub fn avatar_candidates(url: &str) -> Vec<String> {
    let mut out = candidate_urls(url);
    if url.contains("_avatar_big") {
        out.insert(0, url.replace("_avatar_big", "_avatar_small"));
    }
    if url.contains("_avatar_middle") {
        out.insert(0, url.replace("_avatar_middle", "_avatar_small"));
    }
    if !url.contains("size=") && url.contains("avatar.php") {
        out.insert(0, format!("{}&size=small", url));
    }
    out
}

pub fn detect_ext(bytes: &[u8], content_type: &str) -> String {
    if bytes.len() >= 3 && bytes[0] == 0xFF && bytes[1] == 0xD8 {
        return "jpg".to_string();
    }
    if bytes.len() >= 8 && &bytes[0..8] == b"\x89PNG\r\n\x1a\n" {
        return "png".to_string();
    }
    if bytes.len() >= 6 && &bytes[0..6] == b"GIF89a" {
        return "gif".to_string();
    }
    if bytes.len() >= 6 && &bytes[0..6] == b"GIF87a" {
        return "gif".to_string();
    }
    if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return "webp".to_string();
    }
    if bytes.len() >= 2 && &bytes[0..2] == b"BM" {
        return "bmp".to_string();
    }
    let ct = content_type.to_lowercase();
    if ct.contains("png") {
        return "png".to_string();
    }
    if ct.contains("gif") {
        return "gif".to_string();
    }
    if ct.contains("webp") {
        return "webp".to_string();
    }
    if ct.contains("bmp") {
        return "bmp".to_string();
    }
    "jpg".to_string()
}

pub struct DownloadResult {
    /// key = 原始 URL，value = 资源或失败原因
    pub assets: BTreeMap<String, ImageAsset>,
    pub stats: DownloadStats,
}

/// 下载一组 (url, referer)。并发受 gate 控制，失败写回原因。
pub fn download_all(
    fetcher: &Fetcher,
    jobs: &[(String, String)],
    concurrency: usize,
    is_avatar: bool,
) -> DownloadResult {
    let assets = Arc::new(Mutex::new(BTreeMap::<String, ImageAsset>::new()));
    let stats = Arc::new(Mutex::new(DownloadStats::default()));
    let counter = Arc::new(Mutex::new(0usize));
    let total = jobs.len();
    let gate = crate::http::Gate::new(concurrency.clamp(1, 16));

    let thread_pool = rayon::ThreadPoolBuilder::new()
        .num_threads(concurrency.clamp(1, 16))
        .build()
        .expect("线程池创建失败");

    thread_pool.scope(|scope| {
        for (url, referer) in jobs.iter() {
            let assets = Arc::clone(&assets);
            let stats = Arc::clone(&stats);
            let counter = Arc::clone(&counter);
            let gate = &gate;
            scope.spawn(move |_| {
                let candidates = if is_avatar {
                    avatar_candidates(url)
                } else {
                    candidate_urls(url)
                };
                let mut last_reason = String::from("未知原因");
                let mut got = false;
                for cand in candidates {
                    let result = gate.run(|| fetcher.http.get_bytes(&cand, Some(referer)));
                    match result {
                        Ok((bytes, ct)) => {
                            if bytes.len() < MIN_BYTES {
                                last_reason = format!("体积过小（{} 字节）", bytes.len());
                                continue;
                            }
                            if bytes.len() > MAX_BYTES {
                                last_reason = format!("体积过大（{} 字节）", bytes.len());
                                continue;
                            }
                            let ext = detect_ext(&bytes, &ct);
                            let mut guard = assets.lock().unwrap();
                            guard.insert(
                                url.clone(),
                                ImageAsset {
                                    ext,
                                    bytes: bytes.clone(),
                                },
                            );
                            let mut st = stats.lock().unwrap();
                            st.ok += 1;
                            st.total_bytes += bytes.len() as u64;
                            drop(st);
                            drop(guard);
                            let mut c = counter.lock().unwrap();
                            *c += 1;
                            crate::progress::image_tick(*c, total);
                            got = true;
                            break;
                        }
                        Err(e) => {
                            last_reason = format!("{}", e);
                        }
                    }
                }
                if !got {
                    let mut st = stats.lock().unwrap();
                    if last_reason.contains("体积过小") {
                        st.too_small += 1;
                    } else {
                        st.failed += 1;
                    }
                    st.failures
                        .push((url.clone(), last_reason.clone()));
                    let mut c = counter.lock().unwrap();
                    *c += 1;
                    crate::progress::image_tick(*c, total);
                }
            });
        }
    });

    let assets = Arc::try_unwrap(assets)
        .map(|m| m.into_inner().unwrap_or_default())
        .unwrap_or_default();
    let stats = Arc::try_unwrap(stats)
        .map(|m| m.into_inner().unwrap_or_default())
        .unwrap_or_default();
    DownloadResult { assets, stats }
}
