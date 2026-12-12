mod cdp;
mod recovery;
use recovery::{Attempts, Change, FileStamp, Replacement};
use serde_json::{Value, json};
use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};
use std::time::Instant;
use std::{thread, time::Duration};

fn foreground(line: &str) -> Option<bool> {
    let event: Value = serde_json::from_str(line).ok()?;
    if event["returnValue"] == false {
        return None;
    }
    Some(event["appId"].as_str()? == "npo")
}

fn diagnostic(message: &str) {
    // Only fixed messages, never URLs, remote exception text or storage contents.
    #[cfg(target_os = "linux")]
    {
        use std::{fs::OpenOptions, io::Write, os::unix::fs::OpenOptionsExt};
        if let Ok(mut f) = OpenOptions::new()
            .create(true)
            .append(true)
            .mode(0o600)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open("/tmp/npofix.log")
            && let Ok(m) = f.metadata()
            && m.is_file()
        {
            if m.len() >= 8192 {
                let _ = f.set_len(0);
            }
            let _ = writeln!(f, "{message}");
        }
    }
}

fn inspect(action: &str) -> Value {
    let end = Instant::now() + Duration::from_secs(2);
    let mut result = json!({"inspector":false});
    for delay in [0, 150, 350, 700] {
        let delay = Duration::from_millis(delay);
        if Instant::now() + delay >= end {
            break;
        }
        thread::sleep(delay);
        match cdp::page(end) {
            Ok(None) => return json!({"open":false}),
            Ok(Some(page)) => match page.evaluate(action, end) {
                Ok(value) => return value,
                Err(_) => result = json!({"open":true,"busy":true}),
            },
            Err(_) => break,
        }
    }
    result
}

#[cfg(target_os = "linux")]
fn acquire() -> std::io::Result<Option<std::fs::File>> {
    use std::os::unix::io::AsRawFd;
    let lock = std::fs::File::options()
        .create(true)
        .write(true)
        .truncate(false)
        .open("/home/root/npofix/lock")?;
    // The descriptor closes on exec.
    if unsafe { libc::flock(lock.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0 {
        return Ok(Some(lock));
    }
    let err = std::io::Error::last_os_error();
    if err.kind() == std::io::ErrorKind::WouldBlock {
        Ok(None)
    } else {
        Err(err)
    }
}

#[cfg(target_os = "linux")]
fn daemon() -> cdp::Result<()> {
    use std::{
        fs,
        os::unix::{fs::MetadataExt, process::CommandExt},
        sync::mpsc,
    };
    let exe = std::env::current_exe()?;
    let stamp = |m: fs::Metadata| FileStamp(m.dev(), m.ino(), m.len(), m.mtime(), m.mtime_nsec());
    let original = stamp(fs::metadata("/proc/self/exe")?);
    let config = "/home/root/npofix/config.json";
    let hook = "/var/lib/webosbrew/init.d/61-npofix";
    // A simultaneous status check can transiently own the lock.
    let mut lock = acquire()?;
    if lock.is_none() {
        thread::sleep(Duration::from_millis(100));
        lock = acquire()?;
    }
    let Some(_lock) = lock else {
        return Ok(());
    };
    let mut replacement = Replacement::default();
    let mut attempts = Attempts::default();
    let mut startup = true;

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
            let interval = Duration::from_secs(2);
            let wait = attempts.next.map_or(interval, |t| {
                t.saturating_duration_since(std::time::Instant::now())
                    .min(interval)
            });
            let event = rx.recv_timeout(wait);
            let enabled = fs::exists(config).unwrap_or(true);
            let change = match fs::metadata(&exe) {
                Ok(m) => replacement.check(Instant::now(), original, Some(stamp(m))),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                    replacement.check(Instant::now(), original, None)
                }
                Err(_) => Change::Wait,
            };
            if !enabled || change != Change::Wait {
                let _ = child.kill();
                let _ = child.wait();
                if enabled && change == Change::Restart {
                    let err = Command::new(&exe).arg("daemon").exec();
                    diagnostic("Replacement failed to start, retaining existing daemon");
                    eprintln!("{err}");
                    break;
                }
                if change == Change::Remove {
                    let _ = fs::remove_file(hook);
                    let _ = fs::remove_file(config);
                }
                if inspect("restore")["open"] == true {
                    diagnostic("Restore could not attach to NPO");
                }
                return Ok(());
            }
            match event {
                Ok(active) => {
                    // Enabling from the settings UI leaves NPO in the background.
                    // Check for that case once, then rely on foreground events.
                    attempts.foreground(active, startup);
                    startup = false;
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
        #[cfg(target_os = "linux")]
        "running" => println!(
            "{}",
            if matches!(acquire(), Ok(None)) {
                "running"
            } else {
                "stopped"
            }
        ),
        #[cfg(target_os = "linux")]
        "wait-stop" => {
            let end = Instant::now() + Duration::from_secs(10);
            while matches!(acquire(), Ok(None)) {
                if Instant::now() >= end {
                    println!("stopping");
                    break;
                }
                thread::sleep(Duration::from_millis(100));
            }
        }
        "status" | "clear" | "restore" | "patch" => {
            let result = inspect(&arg);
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
