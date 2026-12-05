//! 站点抓取流程：登录、板块、主题列表、主题楼层。

use anyhow::{anyhow, Result};
use scraper::Html;

use crate::http::{HttpClient, Page};
use crate::model::{Board, Post, SourceKind, ThreadContent, ThreadSummary};
use crate::parse;

#[derive(Debug, Clone)]
pub struct LoginOutcome {
    pub success: bool,
    pub message: String,
    pub username: String,
}

pub struct Fetcher {
    pub http: HttpClient,
}

impl Fetcher {
    pub fn new(base: &str) -> Fetcher {
        Fetcher {
            http: HttpClient::new(base),
        }
    }

    pub fn is_logged_in(&self) -> bool {
        self.http
            .cookie_value("cdb_auth")
            .map(|v| !v.is_empty())
            .unwrap_or(false)
    }

    /// 登录：GET 登录页取 formhash/sid，再 POST 表单。
    pub fn login(&self, user: &str, pass: &str) -> Result<LoginOutcome> {
        let login_entry = self.http.forum("logging.php?action=login");
        let page = self.http.get(&login_entry)?;
        if page.status >= 400 {
            return Ok(LoginOutcome {
                success: false,
                message: format!("登录页返回 HTTP {}", page.status),
                username: user.to_string(),
            });
        }
        let html = page.text();
        let form = parse_login_form(&html)
            .ok_or_else(|| anyhow!("登录页未找到表单（可能需要桌面 UA 或站点结构变化）"))?;

        if form.has_captcha {
            return Ok(LoginOutcome {
                success: false,
                message: "站点要求登录验证码，请先在浏览器登录后再使用 Cookie 方式".to_string(),
                username: user.to_string(),
            });
        }

        let mut fields: Vec<(String, String)> = Vec::new();
        for (name, value) in &form.fields {
            let lower = name.to_lowercase();
            if lower.contains("username") || lower == "loginfield" {
                continue;
            }
            if lower.contains("password") {
                continue;
            }
            if lower.contains("answer") {
                fields.push((name.clone(), String::new()));
                continue;
            }
            fields.push((name.clone(), value.clone()));
        }
        fields.push(("loginfield".to_string(), "username".to_string()));
        fields.push((form.user_field.clone(), user.to_string()));
        fields.push((form.pass_field.clone(), pass.to_string()));
        if !fields.iter().any(|(k, _)| k == "cookietime") {
            fields.push(("cookietime".to_string(), "2592000".to_string()));
        }

        let mut url = form.action.clone();
        if !url.contains("loginsubmit") {
            url.push_str(if url.contains('?') { "&" } else { "?" });
            url.push_str("loginsubmit=yes&handlekey=login");
        }
        let form_refs: Vec<(&str, &str)> = fields
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_str()))
            .collect();
        let resp = self.http.post_form(&url, &form_refs, &login_entry)?;
        let body = resp.text();

        let ok = self.is_logged_in()
            || body.contains("欢迎您回来")
            || body.contains("login_succeed")
            || body.contains("您已登录");
        let message = if ok {
            if let Some(name) = self.logged_username(&body) {
                format!("登录成功（{}）", name)
            } else {
                "登录成功".to_string()
            }
        } else if body.contains("密码错误") || body.contains("登录失败") {
            "登录失败：用户名或密码错误".to_string()
        } else if body.contains("验证码") {
            "登录失败：站点要求验证码".to_string()
        } else {
            format!("登录失败：未取得登录态（HTTP {}）", resp.status)
        };
        Ok(LoginOutcome {
            success: ok,
            message,
            username: user.to_string(),
        })
    }

    fn logged_username(&self, body: &str) -> Option<String> {
        let doc = Html::parse_document(body);
        let s = scraper::Selector::parse("cite a, .username, #um a").unwrap();
        doc.select(&s)
            .next()
            .map(|e| e.text().collect::<String>().trim().to_string())
    }

    pub fn boards(&self) -> Result<Vec<Board>> {
        // 前四项为常规首页入口；末几项为兜底：部分站点首页被 Cloudflare 拦截，
        // 但任意可访问的板块页侧边栏仍带有完整板块树。
        let candidates = [
            "index.php",
            "forum.php",
            "index.php?gid=1",
            "my.php",
            "forumdisplay.php?fid=7",
            "forumdisplay.php?fid=9",
            "forumdisplay.php?fid=2",
            "forumdisplay.php?fid=1",
        ];
        let mut last_error: Option<anyhow::Error> = None;
        for path in candidates {
            match self.http.get(&self.http.forum(path)) {
                Ok(page) => {
                    if page.status >= 400 {
                        last_error = Some(anyhow!("{} 返回 HTTP {}", path, page.status));
                        continue;
                    }
                    let boards = parse::parse_boards(&page.text());
                    if !boards.is_empty() {
                        return Ok(self.enrich_board_names(boards));
                    }
                    last_error = Some(anyhow!("{} 未解析到板块", path));
                }
                Err(e) => last_error = Some(e),
            }
        }
        Err(last_error.unwrap_or_else(|| anyhow!("无法获取板块列表")))
    }

    /// 板块树的链接文字常被分页/图标污染，这里统一按板块页 <title> 校正名称。
    fn enrich_board_names(&self, mut boards: Vec<Board>) -> Vec<Board> {
        let mut probed = 0usize;
        for b in boards.iter_mut() {
            if probed >= 30 {
                break;
            }
            probed += 1;
            let url = self.http.forum(&format!("forumdisplay.php?fid={}", b.id));
            if let Ok(page) = self.http.get(&url) {
                if page.status < 400 {
                    let name = parse::board_name_from_title(&page.text());
                    if !name.is_empty() && name != b.name {
                        b.name = name;
                    }
                }
            }
        }
        boards
    }

    pub fn thread_list(
        &self,
        board_id: u32,
        page: u32,
        digest_only: bool,
        order_by_replies: bool,
    ) -> Result<(Vec<ThreadSummary>, u32)> {
        let mut path = format!("forumdisplay.php?fid={}&page={}", board_id, page);
        if digest_only {
            path.push_str("&filter=digest&digest=1");
        }
        if order_by_replies {
            path.push_str("&orderby=replies&ascdesc=DESC");
        }
        let page_obj = self.http.get(&self.http.forum(&path))?;
        if page_obj.status >= 400 {
            return Err(anyhow!("板块 {} 第 {} 页 HTTP {}", board_id, page, page_obj.status));
        }
        let html = page_obj.text();
        let board_name = parse::board_name_from_title(&html);
        let mut list = parse::parse_thread_list(&html, &page_obj.final_url, board_id, &board_name);
        if !board_name.is_empty() {
            for t in &mut list.0 {
                if t.board_name.is_empty() {
                    t.board_name = board_name.clone();
                }
            }
        }
        Ok(list)
    }

    pub fn thread(&self, tid: u32, max_pages: u32) -> Result<ThreadContent> {
        let mut content = ThreadContent {
            tid,
            url: self.http.forum(&format!("viewthread.php?tid={}", tid)),
            ..Default::default()
        };
        let mut all_posts: Vec<Post> = vec![];
        let mut page = 1u32;
        let mut page_count = 1u32;
        let mut title = String::new();
        let mut board_name = String::new();
        loop {
            let url = self.http.forum(&format!("viewthread.php?tid={}&page={}", tid, page));
            let page_obj: Page = match self.http.get(&url) {
                Ok(p) => p,
                Err(e) => {
                    if all_posts.is_empty() {
                        content.error = Some(format!("抓取失败：{}", e));
                    }
                    break;
                }
            };
            if page_obj.status >= 400 {
                if all_posts.is_empty() {
                    content.error = Some(format!("HTTP {}", page_obj.status));
                }
                break;
            }
            let html = page_obj.text();
            if board_name.is_empty() {
                board_name = parse::board_name_from_thread_title(&html);
            }
            let (posts, pages, t) = parse::parse_viewthread(&html, tid);
            if title.is_empty() && !t.is_empty() {
                title = t;
            }
            if posts.is_empty() {
                if all_posts.is_empty() {
                    content.error = Some("页面无楼层数据（可能需要登录或主题已删除）".to_string());
                }
                break;
            }
            page_count = pages;
            let mut added = 0usize;
            for p in posts {
                if !all_posts.iter().any(|x| x.floor == p.floor) {
                    all_posts.push(p);
                    added += 1;
                }
            }
            if added == 0 || page >= max_pages || page >= page_count {
                break;
            }
            page += 1;
        }
        all_posts.sort_by_key(|p| p.floor);
        content.posts = all_posts;
        content.page_count = page_count;
        let mut cleaned = strip_title_suffix(&title, tid);
        // 主题页标题常为「主题 - 板块 - 站点」，截掉站点后还要截掉尾部板块段
        if !board_name.is_empty() {
            let suffix = format!(" - {}", board_name);
            if cleaned.ends_with(&suffix) {
                let keep = cleaned.len() - suffix.len();
                cleaned.truncate(keep);
                cleaned = cleaned.trim().to_string();
            }
        }
        content.title = if cleaned.is_empty() {
            format!("主题 {}", tid)
        } else {
            cleaned
        };
        content.board_name = board_name;
        Ok(content)
    }

    /// 收藏主题
    pub fn favorites(&self) -> Result<Vec<ThreadSummary>> {
        let mut out = vec![];
        for page in 1..=3u32 {
            let path = format!("my.php?item=favorites&type=thread&page={}", page);
            let page_obj = match self.http.get(&self.http.forum(&path)) {
                Ok(p) => p,
                Err(_) => break,
            };
            if page_obj.status >= 400 {
                break;
            }
            let html = page_obj.text();
            let rows = parse::parse_generic_thread_rows(&html, "收藏");
            let before = out.len();
            for r in rows {
                if !out.iter().any(|x: &ThreadSummary| x.tid == r.tid) {
                    out.push(r);
                }
            }
            if out.len() == before {
                break;
            }
            let pages = parse::parse_thread_list(&html, "", 0, "").1;
            if page >= pages {
                break;
            }
        }
        Ok(out)
    }

    /// 我回复过的主题（my.php?item=posts）
    pub fn my_replied(&self) -> Result<Vec<ThreadSummary>> {
        let mut out = vec![];
        for page in 1..=3u32 {
            let path = format!("my.php?item=posts&page={}", page);
            let page_obj = match self.http.get(&self.http.forum(&path)) {
                Ok(p) => p,
                Err(_) => break,
            };
            if page_obj.status >= 400 {
                break;
            }
            let html = page_obj.text();
            let rows = parse::parse_generic_thread_rows(&html, "我的回复");
            let before = out.len();
            for r in rows {
                if !out.iter().any(|x: &ThreadSummary| x.tid == r.tid) {
                    out.push(r);
                }
            }
            if out.len() == before {
                break;
            }
            let pages = parse::parse_thread_list(&html, "", 0, "").1;
            if page >= pages {
                break;
            }
        }
        Ok(out)
    }

    /// 按来源收集待抓主题
    pub fn collect_targets(
        &self,
        source: SourceKind,
        board_ids: &[u32],
        thread_ids: &[u32],
        max_threads: usize,
        boards: &[Board],
    ) -> Result<Vec<ThreadSummary>> {
        let mut out: Vec<ThreadSummary> = vec![];
        match source {
            SourceKind::Favorites => out.extend(self.favorites()?),
            SourceKind::TodayReplied => {
                let rows = self.my_replied()?;
                let today = chrono::Local::now().format("%Y-%m-%d").to_string();
                let filtered: Vec<ThreadSummary> = rows
                    .iter()
                    .filter(|r| r.last_post.contains(&today) || r.last_post.is_empty())
                    .cloned()
                    .collect();
                // 当天无回帖则回退到最近回复
                out.extend(if filtered.is_empty() { rows } else { filtered });
            }
            SourceKind::BoardAll | SourceKind::TodayNew | SourceKind::ReplyRanking => {
                let ids = if board_ids.is_empty() {
                    if source == SourceKind::TodayNew && !boards.is_empty() {
                        // 今日新帖默认枚举全部板块
                        boards.iter().map(|b| b.id).collect::<Vec<_>>()
                    } else {
                        anyhow::bail!(
                            "未选择板块：请先用 --board 指定板块序号，或在菜单 3) 选择板块"
                        );
                    }
                } else {
                    board_ids.to_vec()
                };
                for fid in ids {
                    let name = boards
                        .iter()
                        .find(|b| b.id == fid)
                        .map(|b| b.name.clone())
                        .unwrap_or_default();
                    let (list, _pages) =
                        self.thread_list(fid, 1, false, source == SourceKind::ReplyRanking)?;
                    if source == SourceKind::TodayNew {
                        let today = chrono::Local::now().format("%Y-%m-%d").to_string();
                        let filtered: Vec<ThreadSummary> = list
                            .iter()
                            .filter(|t| t.last_post.contains(&today))
                            .cloned()
                            .collect();
                        out.extend(if filtered.is_empty() { list } else { filtered });
                    } else {
                        out.extend(list.into_iter().map(|mut t| {
                            if t.board_name.is_empty() {
                                t.board_name = name.clone();
                            }
                            t
                        }));
                    }
                }
            }
            SourceKind::BoardDigest => {
                let ids = board_ids.to_vec();
                if ids.is_empty() {
                    anyhow::bail!("未选择板块：请先用 --board 指定板块序号，或在菜单 3) 选择板块");
                }
                for fid in ids {
                    // 精华页逐页取全，直到超出总页数或空页
                    let mut page = 1u32;
                    loop {
                        let (list, pages) = self.thread_list(fid, page, true, false)?;
                        let empty = list.is_empty();
                        out.extend(list);
                        if empty || page >= pages.max(1) || page >= 40 {
                            break;
                        }
                        page += 1;
                    }
                }
            }
            SourceKind::ThreadIds => {
                if thread_ids.is_empty() {
                    anyhow::bail!("来源「指定主题」需要指定主题号：用 --threads 448060,448061 传入");
                }
                for tid in thread_ids {
                    out.push(ThreadSummary {
                        tid: *tid,
                        title: format!("主题 {}", tid),
                        ..Default::default()
                    });
                }
            }
        }
        // 去重
        let mut seen = std::collections::BTreeSet::new();
        out.retain(|t| seen.insert(t.tid));
        if source == SourceKind::ReplyRanking {
            out.sort_by(|a, b| b.replies.cmp(&a.replies));
        }
        out.truncate(max_threads.max(1));
        Ok(out)
    }
}

struct LoginForm {
    action: String,
    fields: Vec<(String, String)>,
    user_field: String,
    pass_field: String,
    has_captcha: bool,
}

fn parse_login_form(html: &str) -> Option<LoginForm> {
    let doc = Html::parse_document(html);
    let form_sel = scraper::Selector::parse("form").unwrap();
    let input_sel = scraper::Selector::parse("input").unwrap();
    for form in doc.select(&form_sel) {
        let action = form.value().attr("action").unwrap_or("");
        if !action.contains("logging.php") && !action.contains("login") {
            continue;
        }
        let mut fields = vec![];
        let mut user_field = "username".to_string();
        let mut pass_field = "password".to_string();
        let mut has_captcha = false;
        for input in form.select(&input_sel) {
            let name = input.value().attr("name").unwrap_or("").to_string();
            if name.is_empty() {
                continue;
            }
            let value = input.value().attr("value").unwrap_or("").to_string();
            let lower = name.to_lowercase();
            if lower.contains("seccode") || lower.contains("captcha") || lower.contains("verify") {
                let itype = input.value().attr("type").unwrap_or("");
                if itype.eq_ignore_ascii_case("text") || itype.is_empty() {
                    has_captcha = true;
                }
            }
            if lower.contains("username") || lower.contains("email") {
                user_field = name.clone();
            }
            if lower.contains("password") {
                pass_field = name.clone();
            }
            fields.push((name, value));
        }
        if fields.iter().any(|(n, _)| n.as_str() == "formhash") || !fields.is_empty() {
            return Some(LoginForm {
                action: action.to_string(),
                fields,
                user_field,
                pass_field,
                has_captcha,
            });
        }
    }
    None
}

fn strip_title_suffix(title: &str, tid: u32) -> String {
    let mut t = title.trim().to_string();
    for suffix in [
        " - 4D4Y",
        " - Hi!PDA",
        " - Powered by Discuz!",
        "_4D4Y",
        " - 论坛",
    ] {
        if let Some(pos) = t.find(suffix) {
            t.truncate(pos);
        }
    }
    let t = t.trim().to_string();
    if t.is_empty() {
        format!("主题 {}", tid)
    } else {
        t
    }
}
