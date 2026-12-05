//! HTTP 客户端：桌面 UA、手工 Cookie 罐、重试、限流、GBK/UTF-8 解码。

use std::collections::BTreeMap;
use std::io::Read;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::{anyhow, Context, Result};

pub const DEFAULT_BASE: &str = "https://www.4d4y.com/forum";
/// 桌面 UA：移动 UA 下登录页缺少 formhash/sid，必须用桌面 UA。
pub const DESKTOP_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 \
(KHTML, like Gecko) Chrome/124.0.0.0 Safari/537.36";

pub type Jar = Arc<Mutex<BTreeMap<String, String>>>;

#[derive(Clone)]
pub struct HttpClient {
    agent: ureq::Agent,
    pub base: String,
    pub jar: Jar,
    min_gap: Arc<Mutex<Instant>>,
    min_interval: Duration,
    pub requests: Arc<Mutex<usize>>,
}

#[derive(Debug)]
pub struct Page {
    pub status: u16,
    pub final_url: String,
    pub bytes: Vec<u8>,
    pub content_type: String,
}

impl Page {
    pub fn text(&self) -> String {
        decode_html(&self.bytes, &self.content_type)
    }
}

impl HttpClient {
    pub fn new(base: &str) -> HttpClient {
        let agent = ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_secs(15))
            .timeout_read(Duration::from_secs(40))
            .timeout_write(Duration::from_secs(20))
            .redirects(5)
            .user_agent(DESKTOP_UA)
            .build();
        HttpClient {
            agent,
            base: normalize_base(base),
            jar: Arc::new(Mutex::new(BTreeMap::new())),
            min_gap: Arc::new(Mutex::new(Instant::now() - Duration::from_secs(1))),
            min_interval: Duration::from_millis(180),
            requests: Arc::new(Mutex::new(0)),
        }
    }

    pub fn request_count(&self) -> usize {
        *self.requests.lock().unwrap()
    }

    pub fn absolute(&self, path_or_url: &str) -> String {
        if path_or_url.starts_with("http://") || path_or_url.starts_with("https://") {
            path_or_url.to_string()
        } else if path_or_url.starts_with('/') {
            // base 形如 https://host/forum
            let host = host_of(&self.base);
            format!("{}{}", host, path_or_url)
        } else {
            format!("{}/{}", self.base.trim_end_matches('/'), path_or_url)
        }
    }

    /// 站内相对路径（相对 forum 目录）
    pub fn forum(&self, path: &str) -> String {
        format!("{}/{}", self.base.trim_end_matches('/'), path.trim_start_matches('/'))
    }

    fn throttle(&self) {
        let mut last = self.min_gap.lock().unwrap();
        let elapsed = last.elapsed();
        if elapsed < self.min_interval {
            std::thread::sleep(self.min_interval - elapsed);
        }
        *last = Instant::now();
    }

    fn cookie_header(&self) -> String {
        let jar = self.jar.lock().unwrap();
        jar.iter()
            .map(|(k, v)| format!("{}={}", k, v))
            .collect::<Vec<_>>()
            .join("; ")
    }

    pub fn cookie_value(&self, name: &str) -> Option<String> {
        self.jar.lock().unwrap().get(name).cloned()
    }

    pub fn set_cookie(&self, name: &str, value: &str) {
        self.jar
            .lock()
            .unwrap()
            .insert(name.to_string(), value.to_string());
    }

    pub fn cookie_dump(&self) -> String {
        self.jar
            .lock()
            .unwrap()
            .iter()
            .map(|(k, v)| format!("{}\t{}", k, v))
            .collect::<Vec<_>>()
            .join("\n")
    }

    pub fn cookie_load(&self, dump: &str) {
        let mut jar = self.jar.lock().unwrap();
        for line in dump.lines() {
            if let Some((k, v)) = line.split_once('\t') {
                if !k.trim().is_empty() {
                    jar.insert(k.trim().to_string(), v.trim().to_string());
                }
            }
        }
    }

    fn absorb_cookies(&self, headers: &[(String, String)]) {
        let mut jar = self.jar.lock().unwrap();
        for (k, v) in headers {
            if !k.eq_ignore_ascii_case("set-cookie") {
                continue;
            }
            let first = v.split(';').next().unwrap_or("").trim();
            if let Some((name, value)) = first.split_once('=') {
                let name = name.trim();
                if name.is_empty() {
                    continue;
                }
                if value.trim().is_empty() || value.trim() == "deleted" {
                    jar.remove(name);
                } else {
                    jar.insert(name.to_string(), value.trim().to_string());
                }
            }
        }
    }

    pub fn get(&self, url: &str) -> Result<Page> {
        self.get_with_referer(url, None)
    }

    pub fn get_with_referer(&self, url: &str, referer: Option<&str>) -> Result<Page> {
        let abs = self.absolute(url);
        let mut last_err: Option<anyhow::Error> = None;
        for attempt in 0..3 {
            self.throttle();
            let cookie = self.cookie_header();
            let mut req = self.agent.get(&abs);
            if !cookie.is_empty() {
                req = req.set("Cookie", &cookie);
            }
            if let Some(r) = referer {
                req = req.set("Referer", r);
            }
            req = req
                .set("Accept", "text/html,application/xhtml+xml,application/xml;q=0.9,image/avif,image/webp,*/*;q=0.8")
                .set("Accept-Language", "zh-CN,zh;q=0.9,en;q=0.8");
            match req.call() {
                Ok(resp) => {
                    *self.requests.lock().unwrap() += 1;
                    let headers = collect_headers(&resp);
                    self.absorb_cookies(&headers);
                    let status = resp.status();
                    let content_type = resp
                        .header("content-type")
                        .unwrap_or("")
                        .to_string();
                    let final_url = resp.get_url().to_string();
                    let mut bytes = Vec::new();
                    let mut reader = resp.into_reader();
                    reader
                        .read_to_end(&mut bytes)
                        .context("读取响应体失败")?;
                    return Ok(Page {
                        status,
                        final_url,
                        bytes,
                        content_type,
                    });
                }
                Err(ureq::Error::Status(code, resp)) => {
                    *self.requests.lock().unwrap() += 1;
                    let headers = collect_headers(&resp);
                    self.absorb_cookies(&headers);
                    let content_type = resp.header("content-type").unwrap_or("").to_string();
                    let final_url = resp.get_url().to_string();
                    let mut bytes = Vec::new();
                    let _ = resp.into_reader().read_to_end(&mut bytes);
                    if code >= 500 && attempt < 2 {
                        last_err = Some(anyhow!("HTTP {}", code));
                        std::thread::sleep(Duration::from_millis(600 * (attempt as u64 + 1)));
                        continue;
                    }
                    // 4xx 也返回页面，交给上层判定（论坛 403 页常常带提示信息）
                    return Ok(Page {
                        status: code,
                        final_url,
                        bytes,
                        content_type,
                    });
                }
                Err(e) => {
                    last_err = Some(anyhow!("{}", e));
                    std::thread::sleep(Duration::from_millis(500 * (attempt as u64 + 1)));
                }
            }
        }
        Err(last_err.unwrap_or_else(|| anyhow!("请求失败")))
    }

    pub fn post_form(&self, url: &str, form: &[(&str, &str)], referer: &str) -> Result<Page> {
        let abs = self.absolute(url);
        let mut last_err: Option<anyhow::Error> = None;
        for attempt in 0..2 {
            self.throttle();
            let cookie = self.cookie_header();
            let mut req = self
                .agent
                .post(&abs)
                .set("Content-Type", "application/x-www-form-urlencoded")
                .set("Referer", referer)
                .set("Origin", &origin_of(&self.base))
                .set(
                    "Accept",
                    "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8",
                );
            if !cookie.is_empty() {
                req = req.set("Cookie", &cookie);
            }
            let pairs: Vec<(&str, &str)> = form.iter().map(|(k, v)| (*k, *v)).collect();
            match req.send_form(&pairs) {
                Ok(resp) => {
                    *self.requests.lock().unwrap() += 1;
                    let headers = collect_headers(&resp);
                    self.absorb_cookies(&headers);
                    let status = resp.status();
                    let content_type = resp.header("content-type").unwrap_or("").to_string();
                    let final_url = resp.get_url().to_string();
                    let mut bytes = Vec::new();
                    resp.into_reader()
                        .read_to_end(&mut bytes)
                        .context("读取响应体失败")?;
                    return Ok(Page {
                        status,
                        final_url,
                        bytes,
                        content_type,
                    });
                }
                Err(ureq::Error::Status(code, resp)) => {
                    *self.requests.lock().unwrap() += 1;
                    let headers = collect_headers(&resp);
                    self.absorb_cookies(&headers);
                    let content_type = resp.header("content-type").unwrap_or("").to_string();
                    let final_url = resp.get_url().to_string();
                    let mut bytes = Vec::new();
                    let _ = resp.into_reader().read_to_end(&mut bytes);
                    return Ok(Page {
                        status: code,
                        final_url,
                        bytes,
                        content_type,
                    });
                }
                Err(e) => {
                    last_err = Some(anyhow!("{}", e));
                    std::thread::sleep(Duration::from_millis(800));
                }
            }
        }
        Err(last_err.unwrap_or_else(|| anyhow!("提交失败")))
    }

    /// 下载二进制（图片等），返回字节与 content-type
    pub fn get_bytes(&self, url: &str, referer: Option<&str>) -> Result<(Vec<u8>, String)> {
        let abs = self.absolute(url);
        self.throttle();
        let cookie = self.cookie_header();
        let mut req = self.agent.get(&abs).set("Accept", "image/*,*/*;q=0.8");
        if !cookie.is_empty() {
            req = req.set("Cookie", &cookie);
        }
        if let Some(r) = referer {
            req = req.set("Referer", r);
        }
        let resp = req.call()?;
        *self.requests.lock().unwrap() += 1;
        let headers = collect_headers(&resp);
        self.absorb_cookies(&headers);
        let ct = resp.header("content-type").unwrap_or("").to_string();
        let mut bytes = Vec::new();
        resp.into_reader()
            .take(16 * 1024 * 1024)
            .read_to_end(&mut bytes)
            .context("读取图片失败")?;
        Ok((bytes, ct))
    }
}

fn collect_headers(resp: &ureq::Response) -> Vec<(String, String)> {
    resp.headers_names()
        .into_iter()
        .flat_map(|name| {
            resp.all(&name)
                .into_iter()
                .map(|v| (name.clone(), v.to_string()))
                .collect::<Vec<_>>()
        })
        .collect()
}

pub fn normalize_base(base: &str) -> String {
    let b = base.trim().trim_end_matches('/').to_string();
    if b.contains("/forum") {
        b
    } else {
        format!("{}/forum", b)
    }
}

pub fn host_of(base: &str) -> String {
    let no_scheme = base
        .trim_start_matches("https://")
        .trim_start_matches("http://");
    let host = no_scheme.split('/').next().unwrap_or(no_scheme);
    let scheme = if base.starts_with("http://") {
        "http"
    } else {
        "https"
    };
    format!("{}://{}", scheme, host)
}

pub fn origin_of(base: &str) -> String {
    host_of(base)
}

/// HTML 解码：优先 Content-Type charset，其次 <meta charset>，再退 UTF-8/GBK 判定。
pub fn decode_html(bytes: &[u8], content_type: &str) -> String {
    let mut label = String::new();
    let ct_lower = content_type.to_lowercase();
    if let Some(idx) = ct_lower.find("charset=") {
        let rest = &content_type[idx + 8..];
        label = rest
            .split(|c| c == ';' || c == ' ' || c == '"' || c == '\'')
            .next()
            .unwrap_or("")
            .trim()
            .to_string();
    }
    if label.is_empty() {
        if let Ok(text_probe) = std::str::from_utf8(&bytes[..bytes.len().min(2048)]) {
            let lower = text_probe.to_lowercase();
            if let Some(idx) = lower.find("charset=") {
                let rest = &text_probe[idx + 8..];
                label = rest
                    .split(|c: char| c == '"' || c == '\'' || c == '>' || c == ';' || c == ' ')
                    .next()
                    .unwrap_or("")
                    .trim()
                    .to_string();
            }
        }
    }
    let label_lower = label.to_lowercase();
    if label_lower.contains("gb") || label_lower.contains("gbk") || label_lower.contains("gb2312") {
        let (cow, _, _) = encoding_rs::GBK.decode(bytes);
        return cow.into_owned();
    }
    if label_lower.contains("big5") {
        let (cow, _, _) = encoding_rs::BIG5.decode(bytes);
        return cow.into_owned();
    }
    match std::str::from_utf8(bytes) {
        Ok(s) => s.to_string(),
        Err(_) => {
            let (cow, _, _) = encoding_rs::GBK.decode(bytes);
            cow.into_owned()
        }
    }
}

/// 简单并发闸门 + 计数，用于图片下载。
pub struct Gate {
    sem: Arc<Mutex<usize>>,
    limit: usize,
}

impl Gate {
    pub fn new(limit: usize) -> Gate {
        Gate {
            sem: Arc::new(Mutex::new(0)),
            limit: limit.max(1),
        }
    }

    pub fn run<T, F: FnOnce() -> T>(&self, f: F) -> T {
        loop {
            {
                let mut cur = self.sem.lock().unwrap();
                if *cur < self.limit {
                    *cur += 1;
                    break;
                }
            }
            std::thread::sleep(Duration::from_millis(8));
        }
        let result = f();
        {
            let mut cur = self.sem.lock().unwrap();
            if *cur > 0 {
                *cur -= 1;
            }
        }
        result
    }
}
