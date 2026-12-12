use crate::cdp;
use serde_json::Value;
use std::time::{Duration, Instant};

#[derive(Default)]
pub struct Attempts {
    last: Option<String>,
    pub next: Option<Instant>,
    retries: usize,
    after_reload: bool,
    active: bool,
}

impl Attempts {
    pub fn foreground(&mut self, active: bool, startup: bool) {
        self.active = active;
        self.next = (active || startup).then(Instant::now);
        self.retries = 0;
    }

    fn schedule(&mut self, delay: Duration) {
        self.next = Some(Instant::now() + delay);
    }

    pub fn tick(&mut self) {
        if self.next.is_none_or(|t| t > Instant::now()) {
            return;
        }
        self.next = None;
        let end = Instant::now() + Duration::from_secs(4);
        match cdp::page(end) {
            Ok(Some(page)) => {
                let known = !page.needs_patch(self.last.as_deref());
                self.try_page(&page.id, known, |action| page.evaluate(action, end));
            }
            Ok(None) if !self.active && !self.after_reload => (),
            _ => self.retry(),
        }
    }

    fn try_page(
        &mut self,
        id: &str,
        known: bool,
        mut eval: impl FnMut(&str) -> cdp::Result<Value>,
    ) {
        let mut action = if self.after_reload {
            "patch-noreload"
        } else {
            "patch"
        };
        if known && !self.after_reload {
            match eval("probe") {
                Ok(v) if v == "patched" => {
                    self.success(id);
                    return;
                }
                Ok(v) if v == "stale" => action = "patch",
                _ => {
                    self.retry();
                    return;
                }
            }
        }
        match eval(action) {
            Ok(v) if v == "patched" => self.success(id),
            Ok(v) if v == "reloaded" => {
                self.after_reload = true;
                self.retries = 0;
                self.schedule(Duration::from_secs(2));
            }
            Err(e) => {
                if e.to_string() == "CDP evaluation failed" {
                    crate::diagnostic("CDP evaluation failed");
                }
                self.retry();
            }
            _ => self.retry(),
        }
    }

    fn success(&mut self, id: &str) {
        self.last = Some(id.to_owned());
        self.after_reload = false;
        self.retries = 0;
        self.next = None;
        if self.active {
            self.schedule(Duration::from_secs(60))
        }
    }

    fn retry(&mut self) {
        const BACKOFF: [u64; 7] = [200, 400, 800, 1200, 2000, 3000, 4000];
        if let Some(ms) = BACKOFF.get(self.retries) {
            self.retries += 1;
            self.schedule(Duration::from_millis(*ms));
        } else if self.active {
            if self.retries == BACKOFF.len() {
                crate::diagnostic("Inspector or NPO page unavailable, retrying slowly");
                self.retries += 1;
            }
            self.schedule(Duration::from_secs(30));
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct FileStamp(pub u64, pub u64, pub u64, pub i64, pub i64);
#[derive(Default)]
pub struct Replacement {
    missing: Option<Instant>,
    candidate: Option<(FileStamp, Instant)>,
}
#[derive(Debug, PartialEq)]
pub enum Change {
    Wait,
    Remove,
    Restart,
}

impl Replacement {
    pub fn check(
        &mut self,
        now: Instant,
        original: FileStamp,
        current: Option<FileStamp>,
    ) -> Change {
        let Some(file) = current else {
            self.candidate = None;
            let since = *self.missing.get_or_insert(now);
            return if now.duration_since(since) >= Duration::from_secs(15) {
                Change::Remove
            } else {
                Change::Wait
            };
        };
        self.missing = None;
        if (file.0, file.1) == (original.0, original.1) || file.2 == 0 {
            self.candidate = None;
        } else if let Some((prev, since)) = self.candidate
            && prev == file
        {
            if now.duration_since(since) >= Duration::from_secs(2) {
                self.candidate = None;
                return Change::Restart;
            }
        } else {
            self.candidate = Some((file, now));
        }
        Change::Wait
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn slow_reload_same_or_new_target() {
        for id in ["a", "b"] {
            let mut a = Attempts::default();
            a.foreground(true, false);
            a.try_page("a", false, |_| Ok(json!("reloaded")));
            for result in ["waiting", "reloaded", "patched"] {
                assert!(a.next.is_some());
                a.try_page(id, false, |cmd| {
                    assert_eq!(cmd, "patch-noreload");
                    Ok(json!(result))
                });
            }
            assert_eq!(a.last.as_deref(), Some(id));
            a.try_page(id, true, |cmd| {
                assert_eq!(cmd, "probe");
                Ok(json!("patched"))
            });
            let mut calls = vec![];
            a.try_page(id, true, |cmd| {
                calls.push(cmd.to_string());
                Ok(json!(if cmd == "probe" { "stale" } else { "patched" }))
            });
            assert_eq!(calls, ["probe", "patch"]);
        }
    }
    #[test]
    fn busy_then_leave() {
        let mut a = Attempts::default();
        a.foreground(true, false);
        for _ in 0..15 {
            a.try_page("a", false, |_| Err("busy".into()));
        }
        assert!(a.next.unwrap() > Instant::now() + Duration::from_secs(25));
        a.foreground(false, false);
        assert!(a.next.is_none());
        a.foreground(false, true);
        a.try_page("a", false, |_| Ok(json!("patched")));
        assert!(a.next.is_none());
    }
    #[test]
    fn replacement_uses_elapsed_time() {
        let mut r = Replacement::default();
        let start = Instant::now();
        let old = FileStamp(1, 2, 100, 1, 1);
        let mut check = |sec, file| r.check(start + Duration::from_secs(sec), old, file);
        for sec in [0, 0, 0, 1, 14] {
            assert_eq!(check(sec, None), Change::Wait)
        }
        let new = Some(FileStamp(1, 3, 200, 2, 0));
        assert_eq!(check(15, Some(FileStamp(1, 3, 100, 1, 0))), Change::Wait);
        assert_eq!(check(18, new), Change::Wait);
        assert_eq!(check(20, new), Change::Restart);
        assert_eq!(check(21, new), Change::Wait);
        assert_eq!(check(23, new), Change::Restart);
        assert_eq!(check(24, None), Change::Wait);
        assert_eq!(check(39, None), Change::Remove);
    }
}
