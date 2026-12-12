mod cdp;
use serde_json::{Value, json};
use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};
use std::{thread, time::Duration};

fn foreground(line: &str) -> Option<bool> {
    let event: Value = serde_json::from_str(line).ok()?;
    if event["returnValue"] == false {
        return None;
    }
    Some(event["appId"].as_str()? == "npo")
}

// A single attempt per wakeup lets foreground changes and uninstall cancel retries.
#[derive(Default)]
struct Attempts {
    last: Option<String>,
    next: Option<std::time::Instant>,
    retries: usize,
    reloaded: bool,
}

impl Attempts {
    fn foreground(&mut self, active: bool) {
        self.next = active.then(std::time::Instant::now);
        self.retries = 0;
        self.reloaded = false;
    }

    fn tick(&mut self) {
        if !self.next.is_some_and(|t| t <= std::time::Instant::now()) {
            return;
        }
        self.next = None;
        if let Ok(Some(page)) = cdp::page() {
            if !page.needs_patch(self.last.as_deref()) {
                return;
            }
            match page.evaluate("patch").ok().as_ref().and_then(Value::as_str) {
                Some("patched") => {
                    self.last = Some(page.id);
                    return;
                }
                Some("reloaded") if !self.reloaded => {
                    self.reloaded = true;
                    self.retries = 0;
                    self.next = Some(std::time::Instant::now() + Duration::from_secs(2));
                    return;
                }
                Some("reloaded") => return,
                _ => (),
            }
        }
        if let Some(&ms) = [200, 400, 800, 1200, 2000, 3000, 4000].get(self.retries) {
            self.retries += 1;
            self.next = Some(std::time::Instant::now() + Duration::from_millis(ms));
        }
    }
}

fn inspect(action: &str) -> cdp::Result<Value> {
    for delay in [0, 150, 350, 700] {
        thread::sleep(Duration::from_millis(delay));
        let Some(page) = cdp::page()? else {
            return Ok(json!({"open":false}));
        };
        if let Ok(value) = page.evaluate(action) {
            return Ok(value);
        }
    }
    Ok(json!({"open":true,"busy":true}))
}

#[cfg(target_os = "linux")]
fn daemon() -> cdp::Result<()> {
    use std::{
        fs,
        os::unix::{fs::MetadataExt, io::AsRawFd, process::CommandExt},
        sync::mpsc,
    };
    let exe = std::env::current_exe()?;
    let original = fs::metadata("/proc/self/exe")?;
    let config = "/home/root/npofix/config.json";
    let hook = "/var/lib/webosbrew/init.d/61-npofix";
    let lock = fs::File::options()
        .create(true)
        .write(true)
        .truncate(false)
        .open("/home/root/npofix/lock")?;
    // The descriptor stays open for this daemon's lifetime and closes on exec.
    if unsafe { libc::flock(lock.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
        return Ok(());
    }
    let mut attempts = Attempts::default();
    let mut startup = true;
    let mut missing = 0;
    loop {
        let mut child = Command::new("luna-send")
            .args([
                "-i",
                "luna://com.webos.applicationManager/getForegroundAppInfo",
                r#"{"subscribe":true}"#,
            ])
            .stdout(Stdio::piped())
            .spawn()?;
        let stream = child.stdout.take().unwrap();
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            for line in BufReader::new(stream).lines().map_while(Result::ok) {
                if let Some(active) = foreground(&line) {
                    if tx.send(active).is_err() {
                        break;
                    }
                } else if serde_json::from_str::<Value>(&line)
                    .is_ok_and(|v| v["returnValue"] == false)
                {
                    break;
                }
            }
        });
        loop {
            let interval = Duration::from_secs(3);
            let wait = attempts.next.map_or(interval, |t| {
                t.saturating_duration_since(std::time::Instant::now())
                    .min(interval)
            });
            let event = rx.recv_timeout(wait);
            let enabled = fs::exists(config)?;
            let current = fs::metadata(&exe);
            if current.is_err() {
                missing += 1
            } else {
                missing = 0
            }
            let updated =
                current.is_ok_and(|m| m.ino() != original.ino() || m.dev() != original.dev());
            if !enabled || updated || missing >= 3 {
                let _ = child.kill();
                let _ = child.wait();
                if enabled && updated {
                    return Err(Command::new(&exe).arg("daemon").exec().into());
                }
                let _ = fs::remove_file(hook);
                let _ = fs::remove_file(config);
                let _ = inspect("restore");
                return Ok(());
            }
            match event {
                Ok(active) => {
                    // Enabling from the settings UI leaves NPO in the background.
                    // Check for that case once, then rely on foreground events.
                    let open = active || (startup && matches!(cdp::page(), Ok(Some(_))));
                    startup = false;
                    attempts.foreground(open);
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
                _ => (),
            }
            attempts.tick();
        }
        let _ = child.kill();
        let _ = child.wait();
        thread::sleep(Duration::from_secs(2));
    }
}
fn main() -> cdp::Result<()> {
    let arg = std::env::args().nth(1).unwrap_or_default();
    match arg.as_str() {
        #[cfg(target_os = "linux")]
        "daemon" => return daemon(),
        "status" | "clear" | "restore" | "patch" => {
            let result = inspect(&arg)?;
            println!("{result}");
        }
        _ => return Err("expected daemon, status, clear, restore or patch".into()),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn leaving_cancels_pending_retry_without_forgetting_target() {
        let mut state = Attempts {
            last: Some("abc".into()),
            ..Default::default()
        };
        state.foreground(true);
        assert!(state.next.is_some());
        state.foreground(false);
        assert!(state.next.is_none());
        assert_eq!(state.last.as_deref(), Some("abc"));
    }

    #[test]
    fn events() {
        assert_eq!(
            foreground(r#"{"returnValue":true,"appId":"npo"}"#),
            Some(true)
        );
        assert_eq!(foreground(r#"{"appId":"npo.other"}"#), Some(false));
        for bad in ["log", "{}", r#"{"returnValue":false,"appId":"npo"}"#] {
            assert_eq!(foreground(bad), None)
        }
    }
}
