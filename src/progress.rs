//! 控制台进度：分段计时（不累加）、图片进度单行刷新、预计剩余。

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Instant;

static IMG_DONE: AtomicUsize = AtomicUsize::new(0);
static IMG_TOTAL: AtomicUsize = AtomicUsize::new(0);
static LINE_OPEN: AtomicBool = AtomicBool::new(false);

pub fn reset_images() {
    IMG_DONE.store(0, Ordering::SeqCst);
    IMG_TOTAL.store(0, Ordering::SeqCst);
}

/// 每条图片任务完成时调用，单行覆盖显示
pub fn image_tick(done: usize, total: usize) {
    IMG_DONE.store(done, Ordering::SeqCst);
    IMG_TOTAL.store(total, Ordering::SeqCst);
    print!(
        "\r下载位置：第 {} / {} 张图片          ",
        done.min(total),
        total
    );
    use std::io::Write;
    let _ = std::io::stdout().flush();
    LINE_OPEN.store(true, Ordering::SeqCst);
}

fn close_line() {
    if LINE_OPEN.swap(false, Ordering::SeqCst) {
        println!();
    }
}

pub fn image_done_label() -> (usize, usize) {
    (
        IMG_DONE.load(Ordering::SeqCst),
        IMG_TOTAL.load(Ordering::SeqCst),
    )
}

pub struct ThreadProgress {
    pub total_threads: usize,
    pub done_threads: usize,
    pub start: Instant,
    pub last_thread_secs: f64,
    pub threads_with_posts: usize,
    pub posts: usize,
    pub images: usize,
}

impl ThreadProgress {
    pub fn new(total_threads: usize) -> ThreadProgress {
        ThreadProgress {
            total_threads,
            done_threads: 0,
            start: Instant::now(),
            last_thread_secs: 0.0,
            threads_with_posts: 0,
            posts: 0,
            images: 0,
        }
    }

    pub fn begin(&self, idx: usize, title: &str) {
        close_line();
        println!(
            "\n[{}/{}] 抓取主题：{}",
            idx + 1,
            self.total_threads,
            truncate(title, 46)
        );
    }

    pub fn finish_thread(&mut self, posts: usize, images: usize, secs: f64) {
        close_line();
        self.done_threads += 1;
        self.last_thread_secs = secs;
        if posts > 0 {
            self.threads_with_posts += 1;
        }
        self.posts += posts;
        self.images += images;
        let avg = self.start.elapsed().as_secs_f64() / self.done_threads as f64;
        let remain_threads = self.total_threads.saturating_sub(self.done_threads);
        let eta = avg * remain_threads as f64;
        println!(
            "    本条已用时 {} · 上一条 {}（每条完成即清零，不累加）· 楼层 {} · 图片 {}",
            crate::store::format_duration(secs),
            crate::store::format_duration(self.last_thread_secs),
            posts,
            images
        );
        println!(
            "    已抓 {} 个主题 · 楼层 {} · 图片 {} · 预计剩余约 {}",
            self.threads_with_posts,
            self.posts,
            self.images,
            if remain_threads == 0 {
                "0 秒".to_string()
            } else {
                crate::store::format_duration(eta)
            }
        );
    }

    pub fn total_secs(&self) -> f64 {
        self.start.elapsed().as_secs_f64()
    }
}

pub fn truncate(s: &str, max_chars: usize) -> String {
    let chars: Vec<char> = s.chars().collect();
    if chars.len() <= max_chars {
        s.to_string()
    } else {
        let mut out: String = chars[..max_chars].iter().collect();
        out.push('…');
        out
    }
}

pub fn step(msg: &str) {
    close_line();
    println!("{}", msg);
}
