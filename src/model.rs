//! 数据模型：站点、板块、主题、楼层、设置、产出记录。

use serde::{Deserialize, Serialize};

/// 抓取来源，与安卓版一一对应。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SourceKind {
    /// 我的收藏
    Favorites,
    /// 板块全部主题
    BoardAll,
    /// 板块精华
    BoardDigest,
    /// 今日新帖（按本地日期过滤）
    TodayNew,
    /// 今日我回复过的（my.php?item=posts）
    TodayReplied,
    /// 按回帖数排行
    ReplyRanking,
    /// 手动指定主题 id
    ThreadIds,
}

impl SourceKind {
    pub fn label(self) -> &'static str {
        match self {
            SourceKind::Favorites => "我的收藏",
            SourceKind::BoardAll => "板块全部",
            SourceKind::BoardDigest => "板块精华",
            SourceKind::TodayNew => "今日新帖",
            SourceKind::TodayReplied => "今日我回复过的",
            SourceKind::ReplyRanking => "按回帖数排行",
            SourceKind::ThreadIds => "指定主题",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            SourceKind::Favorites => "favorites",
            SourceKind::BoardAll => "board_all",
            SourceKind::BoardDigest => "board_digest",
            SourceKind::TodayNew => "today_new",
            SourceKind::TodayReplied => "today_replied",
            SourceKind::ReplyRanking => "reply_ranking",
            SourceKind::ThreadIds => "thread_ids",
        }
    }

    pub fn from_key(key: &str) -> Option<SourceKind> {
        match key.trim() {
            "favorites" | "fav" => Some(SourceKind::Favorites),
            "board_all" | "board-all" | "board" => Some(SourceKind::BoardAll),
            "board_digest" | "board-digest" | "digest" => Some(SourceKind::BoardDigest),
            "today_new" | "today-new" | "new" => Some(SourceKind::TodayNew),
            "today_replied" | "today-replied" | "replied" => Some(SourceKind::TodayReplied),
            "reply_ranking" | "reply-ranking" | "ranking" => Some(SourceKind::ReplyRanking),
            "thread_ids" | "thread" | "threads" => Some(SourceKind::ThreadIds),
            _ => None,
        }
    }

    pub fn all() -> Vec<SourceKind> {
        vec![
            SourceKind::Favorites,
            SourceKind::BoardAll,
            SourceKind::BoardDigest,
            SourceKind::TodayNew,
            SourceKind::TodayReplied,
            SourceKind::ReplyRanking,
            SourceKind::ThreadIds,
        ]
    }

    /// 该来源是否需要板块 id
    pub fn needs_board(self) -> bool {
        matches!(
            self,
            SourceKind::BoardAll | SourceKind::BoardDigest | SourceKind::ReplyRanking
        )
    }

    /// 该来源是否依赖登录态
    pub fn needs_login(self) -> bool {
        matches!(self, SourceKind::Favorites | SourceKind::TodayReplied)
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Board {
    pub id: u32,
    pub name: String,
    pub group: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ThreadSummary {
    pub tid: u32,
    pub title: String,
    pub author: String,
    pub replies: u32,
    pub views: u32,
    pub last_post: String,
    pub digest: bool,
    pub board_id: u32,
    pub board_name: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Post {
    pub floor: u32,
    pub author: String,
    pub uid: String,
    pub posted_at: String,
    /// 已清洗的正文 HTML 片段
    pub body_html: String,
    /// 正文图片的原始 URL 列表，与 body_html 中 img 一一对应
    pub images: Vec<String>,
    /// 引用块纯文本（如有）
    pub quote: Option<String>,
    /// 头像候选 URL
    pub avatar: Option<String>,
    /// 签名纯文本
    pub signature: Option<String>,
    pub is_op: bool,
    /// 作者详细信息（用户组、等级、UID、帖子、积分、精华、注册时间、在线时间、最后登录、来自等）
    #[serde(default)]
    pub author_info: Vec<(String, String)>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ThreadContent {
    pub tid: u32,
    pub title: String,
    pub url: String,
    pub board_name: String,
    pub posts: Vec<Post>,
    pub page_count: u32,
    /// 抓取失败原因（若有）
    pub error: Option<String>,
}

impl ThreadContent {
    pub fn image_count(&self) -> usize {
        self.posts.iter().map(|p| p.images.len()).sum()
    }
}

/// 全部设置：持久化为 JSON，绝不含密码。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub site: String,
    pub username: String,
    pub output_dir: String,
    pub source: SourceKind,
    pub board_ids: Vec<u32>,
    pub thread_ids: Vec<u32>,
    pub include_images: bool,
    pub include_avatars: bool,
    /// 导出作者详细信息（用户组 / 等级 / UID / 帖子 / 积分 / 精华 / 注册时间 / 在线时间 / 来自）
    pub include_author_detail: bool,
    pub max_threads: usize,
    pub max_pages_per_thread: usize,
    pub concurrency: usize,
    pub lan_port: u16,
    pub use_saved_cookie: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            site: crate::http::DEFAULT_BASE.to_string(),
            username: String::new(),
            output_dir: crate::store::default_output_dir(),
            source: SourceKind::BoardAll,
            board_ids: vec![],
            thread_ids: vec![],
            include_images: true,
            include_avatars: true,
            include_author_detail: true,
            max_threads: 20,
            max_pages_per_thread: 2,
            concurrency: 8,
            lan_port: 8080,
            use_saved_cookie: true,
        }
    }
}

/// 产出记录，等价于安卓版 ExportRecord。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ExportRecord {
    pub name: String,
    pub path: String,
    pub size_bytes: u64,
    pub time_millis: u64,
    pub threads: usize,
    pub posts: usize,
    pub images: usize,
}
