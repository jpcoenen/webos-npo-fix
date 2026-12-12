use serde_json::{Value, json};
use std::io::Write;
use std::{
    io::{BufRead, BufReader, Read},
    net::TcpStream,
    time::Duration,
};
use tungstenite::Message;
pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn connect() -> Result<TcpStream> {
    let timeout = Duration::from_secs(5);
    let s = TcpStream::connect_timeout(&"127.0.0.1:9998".parse()?, timeout)?;
    s.set_read_timeout(Some(timeout))?;
    s.set_write_timeout(Some(timeout))?;
    Ok(s)
}

fn body(mut r: impl BufRead) -> Result<Vec<u8>> {
    let mut lines = (&mut r).take(16384).lines();
    let status = lines.next().ok_or("missing status")??;
    if status.split_whitespace().nth(1) != Some("200") {
        return Err("HTTP error".into());
    }
    let mut len = None;
    loop {
        let line = lines.next().ok_or("incomplete headers")??;
        if line.is_empty() {
            break;
        }
        if let Some((key, value)) = line.split_once(':') {
            if key.eq_ignore_ascii_case("content-length") {
                len = Some(value.trim().parse::<usize>()?);
            }
        }
    }
    let n = len
        .filter(|n| *n <= 2_097_152)
        .ok_or("invalid content length")?;
    let mut data = vec![0; n];
    r.read_exact(&mut data)?;
    Ok(data)
}

#[derive(Debug)]
pub struct Page {
    pub id: String,
    available: bool,
}
fn discover(pages: &Value) -> Option<Page> {
    pages.as_array()?.iter().find_map(|p| {
        if p["type"] != "page"
            || !p["url"]
                .as_str()?
                .starts_with("https://smarttv.npoplayer.nl/")
        {
            return None;
        }
        let id = p["id"].as_str()?;
        if id.is_empty() || !id.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-') {
            return None;
        }
        Some(Page {
            id: id.into(),
            available: p["webSocketDebuggerUrl"]
                .as_str()
                .is_some_and(|s| !s.is_empty()),
        })
    })
}
pub fn page() -> Result<Option<Page>> {
    let mut s = connect()?;
    s.write_all(b"GET /json HTTP/1.1\r\nHost: 127.0.0.1:9998\r\n\r\n")?;
    Ok(discover(&serde_json::from_slice(&body(BufReader::new(
        s,
    ))?)?))
}
impl Page {
    pub fn needs_patch(&self, last: Option<&str>) -> bool {
        last != Some(self.id.as_str())
    }
    pub fn evaluate(&self, action: &str) -> Result<Value> {
        if !self.available {
            return Err("DevTools busy".into());
        }
        let url = format!("ws://127.0.0.1:9998/devtools/page/{}", self.id);
        let (mut ws, _) = tungstenite::client(url.as_str(), connect()?)?;
        let expression = format!("{}({})", include_str!("shim.js"), json!(action));
        let request = json!({"id":1,"method":"Runtime.evaluate","params":{"expression":expression,"returnByValue":true}});
        ws.send(Message::text(request.to_string()))?;
        loop {
            let msg = ws.read()?;
            if !msg.is_text() {
                continue;
            }
            let reply: Value = serde_json::from_str(msg.to_text()?)?;
            if reply["id"] != 1 {
                continue;
            }
            let _ = ws.close(None);
            let value = &reply["result"]["result"]["value"];
            if value.is_null() || value == "waiting" {
                return Err("page not ready".into());
            }
            return Ok(value.clone());
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn persistent_http() {
        let mut input = &b"HTTP/1.1 200 OK\r\ncOntEnt-LENGTH:2\r\n\r\n[]extra"[..];
        assert_eq!(body(&mut input).unwrap(), b"[]");
        assert_eq!(input, b"extra");
        for h in ["", "Content-Length:9\r\n", "Content-Length:99999999\r\n"] {
            assert!(body(format!("HTTP/1.1 200 OK\r\n{h}\r\n[]").as_bytes()).is_err())
        }
    }
    #[test]
    fn targets() {
        let mut pages = json!([{"type":"page","url":"https://other/?npoplayer","id":"wrong"},{"type":"page","url":"https://smarttv.npoplayer.nl/","id":"abc-123"}]);
        let p = discover(&pages).unwrap();
        assert!(!p.available);
        assert!(p.needs_patch(None));
        assert!(!p.needs_patch(Some("abc-123")));
        pages[1]["id"] = json!("new");
        pages[1]["webSocketDebuggerUrl"] = json!("ws://localhost");
        let new = discover(&pages).unwrap();
        assert!(new.available && new.needs_patch(Some(&p.id)));
    }
}
