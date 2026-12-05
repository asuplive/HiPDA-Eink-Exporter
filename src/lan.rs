//! 局域网分享：本机起 HTTP 服务，墨水屏浏览器直接下载 EPUB。
//! 地址带一次性口令，避免同网段被扫到文件列表；支持 HEAD 与 Range 断点续传。

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::net::UdpSocket;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{anyhow, Result};
use tiny_http::{Header, Method, Response, Server, StatusCode};

/// URL 路径编码：保留字母数字与 `.` `-` `_` `~`，确保下载链接带 .epub 后缀
const URL_SAFE: &percent_encoding::AsciiSet = &percent_encoding::NON_ALPHANUMERIC
    .remove(b'.')
    .remove(b'-')
    .remove(b'_')
    .remove(b'~');

pub struct LanShare {
    pub url: String,
    pub ip: String,
    pub port: u16,
    pub token: String,
    pub file_count: usize,
    stop: Arc<AtomicBool>,
    server: Arc<Server>,
}

impl LanShare {
    pub fn stop(&self) {
        self.stop.store(true, Ordering::SeqCst);
        self.server.unblock();
    }
}

pub fn local_ipv4() -> String {
    if let Ok(socket) = UdpSocket::bind("0.0.0.0:0") {
        if socket.connect("223.5.5.5:80").is_ok() {
            if let Ok(addr) = socket.local_addr() {
                let ip = addr.ip().to_string();
                if !ip.starts_with("127.") && !ip.starts_with("169.254.") {
                    return ip;
                }
            }
        }
    }
    "127.0.0.1".to_string()
}

fn token_of(seed: u128) -> String {
    let mut v = seed;
    let mut digits = String::new();
    for _ in 0..5 {
        v = v.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        digits.push(char::from(b'0' + ((v >> 33) % 10) as u8));
    }
    digits
}

pub fn start(files: Vec<PathBuf>, preferred_port: u16) -> Result<LanShare> {
    let files: Vec<PathBuf> = files.into_iter().filter(|p| p.exists()).collect();
    if files.is_empty() {
        return Err(anyhow!("没有可分享的文件，请先生成 EPUB"));
    }
    let mut last_err: Option<anyhow::Error> = None;
    let mut bound: Option<(Server, u16)> = None;
    for offset in 0..20u16 {
        let port = preferred_port.saturating_add(offset);
        match Server::http(("0.0.0.0", port)) {
            Ok(s) => {
                bound = Some((s, port));
                break;
            }
            Err(e) => last_err = Some(anyhow!("端口 {} 无法监听：{}", port, e)),
        }
    }
    let (server, port) = bound.ok_or_else(|| {
        last_err.unwrap_or_else(|| anyhow!("8080-8100 端口均被占用，无法开启分享"))
    })?;

    let seed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(1)
        ^ (std::process::id() as u128);
    let token = token_of(seed);
    let ip = local_ipv4();
    let url = format!("http://{}:{}/{}/", ip, port, token);

    let stop = Arc::new(AtomicBool::new(false));
    let server = Arc::new(server);
    let file_count = files.len();
    let files = Arc::new(files.clone());
    let token_clone = token.clone();
    let stop_clone = Arc::clone(&stop);
    let server_clone = Arc::clone(&server);

    std::thread::spawn(move || {
        for request in server_clone.incoming_requests() {
            if stop_clone.load(Ordering::SeqCst) {
                break;
            }
            let token = token_clone.clone();
            let files = Arc::clone(&files);
            std::thread::spawn(move || {
                let _ = handle(request, &token, &files);
            });
        }
    });

    Ok(LanShare {
        url,
        ip,
        port,
        token,
        file_count,
        stop,
        server,
    })
}

fn header(k: &str, v: &str) -> Header {
    Header::from_bytes(k.as_bytes(), v.as_bytes()).expect("头部非法")
}

fn handle(request: tiny_http::Request, token: &str, files: &[PathBuf]) -> Result<()> {
    let url = request.url().to_string();
    let path_only = url.split('?').next().unwrap_or("").to_string();
    let parts: Vec<&str> = path_only.split('/').filter(|s| !s.is_empty()).collect();

    if parts.is_empty() {
        let redirect = format!("/{}/", token);
        let resp = Response::empty(StatusCode(302)).with_header(header("Location", &redirect));
        return request.respond(resp).map_err(|e| anyhow!("{}", e));
    }
    if parts[0] != token {
        let body = "<!DOCTYPE html><html><head><meta charset=\"utf-8\"/><title>404</title></head>\
<body style=\"background:#fff;color:#000;font-family:serif\"><h1>404</h1>\
<p>口令无效，请使用完整分享地址。</p></body></html>";
        let resp = Response::from_string(body)
            .with_status_code(StatusCode(404))
            .with_header(header("Content-Type", "text/html; charset=utf-8"));
        return request.respond(resp).map_err(|e| anyhow!("{}", e));
    }

    if parts.len() == 1 {
        let body = index_html(token, files);
        let resp = Response::from_string(body)
            .with_header(header("Content-Type", "text/html; charset=utf-8"))
            .with_header(header("Cache-Control", "no-store"));
        return request.respond(resp).map_err(|e| anyhow!("{}", e));
    }

    if parts[1] == "f" {
        let idx = parts.get(2).and_then(|s| s.parse::<usize>().ok());
        match idx.and_then(|i| files.get(i)) {
            Some(f) => return serve_file(request, f),
            None => return not_found(request, "文件序号无效或文件已不存在。"),
        }
    }
    not_found(request, "页面不存在。")
}

fn not_found(request: tiny_http::Request, message: &str) -> Result<()> {
    let body = format!(
        "<!DOCTYPE html><html><head><meta charset=\"utf-8\"/><title>404</title></head>\
<body style=\"background:#fff;color:#000;font-family:serif\"><h1>404</h1>\
<p>{}</p></body></html>",
        escape(message)
    );
    let resp = Response::from_string(body)
        .with_status_code(StatusCode(404))
        .with_header(header("Content-Type", "text/html; charset=utf-8"));
    request.respond(resp).map_err(|e| anyhow!("{}", e))
}

fn index_html(token: &str, files: &[PathBuf]) -> String {
    let mut items = String::new();
    for (idx, f) in files.iter().enumerate() {
        let name = f
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| format!("file-{}", idx));
        let size = std::fs::metadata(f).map(|m| m.len()).unwrap_or(0);
        items.push_str(&format!(
            "<li><a href=\"/{}/f/{}/{}\">{}</a><span class=\"size\">{}</span></li>\n",
            token,
            idx,
            percent_encoding::utf8_percent_encode(&name, URL_SAFE),
            escape(&name),
            crate::store::human_size(size)
        ));
    }
    format!(
        r#"<!DOCTYPE html>
<html lang="zh-CN"><head><meta charset="utf-8"/>
<meta name="viewport" content="width=device-width,initial-scale=1"/>
<title>墨水屏论坛下载器 · 局域网分享</title>
<style>
html,body{{background:#fff;color:#000;}}
body{{font-family:"Noto Serif CJK SC","Source Han Serif SC",serif;font-size:118%;line-height:1.62;margin:0.9em;}}
h1{{font-size:1.3em;border-bottom:2px solid #000;padding-bottom:0.35em;margin:0.4em 0 0.8em;}}
ul{{list-style:none;padding:0;margin:0;}}
li{{border:1px solid #000;border-radius:8px;padding:0.6em 0.7em;margin:0.7em 0;}}
li a{{color:#000;text-decoration:none;font-weight:bold;}}
span.size{{display:block;font-size:0.78em;margin-top:0.25em;}}
p.tip{{font-size:0.8em;border-top:1px dotted #000;padding-top:0.5em;margin-top:1em;}}
</style></head>
<body>
<h1>可下载文件（{} 个）</h1>
<ul>
{}</ul>
<p class="tip">点击文件名即可在墨水屏浏览器中下载。请保持电脑与本设备在同一 WiFi 下。地址含一次性口令，关闭分享后立即失效。</p>
</body></html>
"#,
        files.len(),
        items
    )
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn content_disposition(name: &str) -> String {
    let ascii_fallback: String = name
        .chars()
        .map(|c| if c.is_ascii() && c != '"' { c } else { '_' })
        .collect();
    let encoded = percent_encoding::utf8_percent_encode(name, percent_encoding::NON_ALPHANUMERIC)
        .to_string();
    format!(
        "attachment; filename=\"{}\"; filename*=UTF-8''{}",
        ascii_fallback, encoded
    )
}

fn serve_file(request: tiny_http::Request, path: &PathBuf) -> Result<()> {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "download.epub".to_string());
    let mut file = File::open(path)?;
    let total = file.metadata()?.len();
    let is_head = request.method() == &Method::Head;

    let range_header = request
        .headers()
        .iter()
        .find(|h| h.field.equiv("Range"))
        .map(|h| h.value.as_str().to_string());

    let mut start = 0u64;
    let mut end = total.saturating_sub(1);
    let mut partial = false;
    if let Some(r) = range_header {
        if let Some(spec) = r.strip_prefix("bytes=") {
            let spec = spec.split(',').next().unwrap_or("").trim();
            let mut it = spec.split('-');
            let s = it.next().unwrap_or("").trim();
            let e = it.next().unwrap_or("").trim();
            if s.is_empty() {
                // bytes=-N 取末尾 N 字节
                if let Ok(n) = e.parse::<u64>() {
                    if n > 0 && n <= total {
                        start = total - n;
                        end = total - 1;
                        partial = true;
                    }
                }
            } else {
                start = s.parse::<u64>().unwrap_or(0);
                if !e.is_empty() {
                    end = e.parse::<u64>().unwrap_or(total.saturating_sub(1));
                }
                if end >= total {
                    end = total.saturating_sub(1);
                }
                partial = start <= end && start < total;
            }
        }
    }
    if !partial {
        start = 0;
        end = total.saturating_sub(1);
    }
    let length = if total == 0 { 0 } else { end - start + 1 };

    let mut reader: Box<dyn Read + Send> = if is_head || length == 0 {
        Box::new(std::io::empty())
    } else {
        file.seek(SeekFrom::Start(start))?;
        Box::new(file.take(length))
    };

    let mut resp = Response::new(
        if partial {
            StatusCode(206)
        } else {
            StatusCode(200)
        },
        vec![
            header("Content-Type", "application/epub+zip"),
            header("Content-Disposition", &content_disposition(&name)),
            header("Accept-Ranges", "bytes"),
        ],
        reader,
        Some(length as usize),
        None,
    );
    if partial {
        resp = resp.with_header(header(
            "Content-Range",
            &format!("bytes {}-{}/{}", start, end, total),
        ));
    }
    request.respond(resp).map_err(|e| anyhow!("{}", e))
}

/// 供测试使用：等待服务就绪
pub fn wait_ready(port: u16) -> bool {
    for _ in 0..50 {
        if std::net::TcpStream::connect_timeout(
            &format!("127.0.0.1:{}", port).parse().unwrap(),
            Duration::from_millis(120),
        )
        .is_ok()
        {
            return true;
        }
        std::thread::sleep(Duration::from_millis(40));
    }
    false
}

/// 冗余字段，避免编译警告
pub fn _keep(share: &LanShare) -> (usize, Arc<Mutex<()>>) {
    (share.file_count, Arc::new(Mutex::new(())))
}
