//! HTTP POST for the language model clients: plain http:// over a TCP connection (local
//! servers such as Ollama), and https:// through curl, which honors the HTTPS_PROXY and
//! NO_PROXY settings (the provider's API). The reply's status, headers and body are returned.
//!
//! Major items: [`post`], [`Response`]. Used by the LLM clients and the Frontier model LLM client.

use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;

/// An HTTP reply: its status, headers (names in lower case) and body.
#[derive(Debug, Clone)]
pub struct Response {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: String,
}

impl Response {
    //=======================================
    /// The first value of a header.
    ///
    /// * `name` - the header's name (any case)
    ///
    /// Returns the value, or None.
    pub fn header(&self, name: &str) -> Option<&str> {
        let name = name.to_ascii_lowercase();
        self.headers.iter().find(|(key, _)| *key == name).map(|(_, value)| value.as_str())
    }
}

/// Why a request failed: the server could not be reached, or another error.
#[derive(Debug, Clone)]
pub enum Failure {
    Connect(String),
    Other(String),
}

impl std::fmt::Display for Failure {
    //=======================================
    /// Write the failure's message.
    ///
    /// * `f` - the formatter
    ///
    /// Returns the result of writing.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Failure::Connect(text) | Failure::Other(text) => write!(f, "{}", text),
        }
    }
}

//=======================================
/// POST a JSON body.
///
/// * `url` - the address (http:// or https://)
/// * `body` - the body
/// * `headers` - extra headers (name, value)
/// * `timeout` - how long to wait for the reply
/// * `connect_timeout` - how long to wait for the connection
///
/// Returns the reply, or why it failed.
pub fn post(url: &str, body: &str, headers: &[(String, String)], timeout: Duration, connect_timeout: Duration) -> Result<Response, Failure> {
    if let Some(rest) = url.strip_prefix("http://") {
        post_plain(rest, body, headers, timeout, connect_timeout)
    } else if url.starts_with("https://") {
        post_curl(url, body, headers, timeout, connect_timeout)
    } else {
        Err(Failure::Other(format!("unsupported address {}", url)))
    }
}

//=======================================
/// POST over a plain TCP connection.
///
/// * `rest` - the address after http://
/// * `body` - the body
/// * `headers` - extra headers
/// * `timeout` - how long to wait for the reply
/// * `connect_timeout` - how long to wait for the connection
///
/// Returns the reply, or why it failed.
fn post_plain(rest: &str, body: &str, headers: &[(String, String)], timeout: Duration, connect_timeout: Duration) -> Result<Response, Failure> {
    let (host_port, path) = match rest.find('/') {
        Some(slash) => (&rest[..slash], &rest[slash..]),
        None => (rest, "/"),
    };
    let address = if host_port.contains(':') { host_port.to_string() } else { format!("{}:80", host_port) };
    let addrs: Vec<_> = address.to_socket_addrs().map_err(|e| Failure::Connect(e.to_string()))?.collect();
    let mut stream = None;
    let mut last = String::from("no address");
    for addr in addrs {
        match TcpStream::connect_timeout(&addr, connect_timeout) {
            Ok(found) => {
                stream = Some(found);
                break;
            }
            Err(error) => last = error.to_string(),
        }
    }
    let mut stream = stream.ok_or(Failure::Connect(last))?;
    stream.set_read_timeout(Some(timeout)).ok();
    stream.set_write_timeout(Some(timeout)).ok();
    let mut request = format!("POST {} HTTP/1.1\r\nHost: {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n", path, host_port, body.len());
    for (name, value) in headers {
        request.push_str(&format!("{}: {}\r\n", name, value));
    }
    request.push_str("\r\n");
    request.push_str(body);
    stream.write_all(request.as_bytes()).map_err(|e| Failure::Other(e.to_string()))?;
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).map_err(|e| Failure::Other(if e.kind() == std::io::ErrorKind::WouldBlock || e.kind() == std::io::ErrorKind::TimedOut { "request timed out".to_string() } else { e.to_string() }))?;
    parse_response(&raw)
}

//=======================================
/// Parse a raw HTTP reply: status line, headers, and a body by length, chunks or to the
/// end.
///
/// * `raw` - the bytes
///
/// Returns the reply, or an error.
fn parse_response(raw: &[u8]) -> Result<Response, Failure> {
    let split = raw.windows(4).position(|w| w == b"\r\n\r\n").ok_or_else(|| Failure::Other("malformed reply".to_string()))?;
    let head = String::from_utf8_lossy(&raw[..split]).to_string();
    let rest = &raw[split + 4..];
    let mut lines = head.split("\r\n");
    let status_line = lines.next().unwrap_or("");
    let status: u16 = status_line.split_whitespace().nth(1).and_then(|s| s.parse().ok()).ok_or_else(|| Failure::Other(format!("malformed status line: {}", status_line)))?;
    let mut headers = Vec::new();
    for line in lines {
        if let Some((name, value)) = line.split_once(':') {
            headers.push((name.trim().to_ascii_lowercase(), value.trim().to_string()));
        }
    }
    let response = Response { status, headers, body: String::new() };
    let body = if response.header("transfer-encoding").is_some_and(|v| v.to_ascii_lowercase().contains("chunked")) {
        dechunk(rest)
    } else if let Some(length) = response.header("content-length").and_then(|v| v.parse::<usize>().ok()) {
        rest[..length.min(rest.len())].to_vec()
    } else {
        rest.to_vec()
    };
    Ok(Response { body: String::from_utf8_lossy(&body).to_string(), ..response })
}

//=======================================
/// Join the chunks of a chunked body.
///
/// * `data` - the chunked body
///
/// Returns the body.
fn dechunk(mut data: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    loop {
        let Some(eol) = data.windows(2).position(|w| w == b"\r\n") else { break };
        let size_text = String::from_utf8_lossy(&data[..eol]).to_string();
        let size = usize::from_str_radix(size_text.split(';').next().unwrap_or("").trim(), 16).unwrap_or(0);
        data = &data[eol + 2..];
        if size == 0 || size > data.len() {
            break;
        }
        out.extend_from_slice(&data[..size]);
        data = &data[(size + 2).min(data.len())..];
    }
    out
}

//=======================================
/// POST through curl (for https): the headers and body go through files and standard
/// input, so no secret is on curl's command line.
///
/// * `url` - the address
/// * `body` - the body
/// * `headers` - extra headers
/// * `timeout` - how long to wait for the reply
/// * `connect_timeout` - how long to wait for the connection
///
/// Returns the reply, or why it failed.
fn post_curl(url: &str, body: &str, headers: &[(String, String)], timeout: Duration, connect_timeout: Duration) -> Result<Response, Failure> {
    let dir = std::env::temp_dir().join(format!("nl2kif-http-{}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0)));
    std::fs::create_dir_all(&dir).map_err(|e| Failure::Other(e.to_string()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700));
    }
    let body_file = dir.join("body");
    let header_file = dir.join("headers");
    let out_file = dir.join("out");
    let result = (|| {
        std::fs::write(&body_file, body).map_err(|e| Failure::Other(e.to_string()))?;
        let mut config = String::new();
        config.push_str(&format!("url = \"{}\"\n", escape_config(url)));
        config.push_str("request = \"POST\"\n");
        config.push_str("header = \"Content-Type: application/json\"\n");
        for (name, value) in headers {
            config.push_str(&format!("header = \"{}: {}\"\n", escape_config(name), escape_config(value)));
        }
        config.push_str(&format!("data-binary = \"@{}\"\n", escape_config(&body_file.to_string_lossy())));
        config.push_str(&format!("dump-header = \"{}\"\n", escape_config(&header_file.to_string_lossy())));
        config.push_str(&format!("output = \"{}\"\n", escape_config(&out_file.to_string_lossy())));
        config.push_str(&format!("max-time = {}\n", timeout.as_secs().max(1)));
        config.push_str(&format!("connect-timeout = {}\n", connect_timeout.as_secs().max(1)));
        config.push_str("silent\nshow-error\n");
        let mut child = std::process::Command::new("curl")
            .arg("--config")
            .arg("-")
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .map_err(|e| Failure::Other(format!("cannot run curl: {}", e)))?;
        child.stdin.take().unwrap().write_all(config.as_bytes()).map_err(|e| Failure::Other(e.to_string()))?;
        let output = child.wait_with_output().map_err(|e| Failure::Other(e.to_string()))?;
        if !output.status.success() {
            let message = String::from_utf8_lossy(&output.stderr).trim().replace("curl: ", "");
            let code = output.status.code().unwrap_or(-1);
            return Err(if matches!(code, 6 | 7 | 28 | 35 | 56) { Failure::Connect(message) } else { Failure::Other(message) });
        }
        let head = std::fs::read(&header_file).map_err(|e| Failure::Other(e.to_string()))?;
        let reply = std::fs::read(&out_file).unwrap_or_default();
        // the last header block (after any 100 Continue or proxy CONNECT replies)
        let head = String::from_utf8_lossy(&head).to_string();
        let blocks: Vec<&str> = head.split("\r\n\r\n").filter(|block| !block.trim().is_empty()).collect();
        let last = blocks.last().copied().unwrap_or("");
        let mut raw = last.as_bytes().to_vec();
        raw.extend_from_slice(b"\r\n\r\n");
        let parsed = parse_response(&raw)?;
        Ok(Response { body: String::from_utf8_lossy(&reply).to_string(), ..parsed })
    })();
    let _ = std::fs::remove_dir_all(&dir);
    result
}

//=======================================
/// Escape a value for a curl config file's double quotes.
///
/// * `text` - the value
///
/// Returns it escaped.
fn escape_config(text: &str) -> String {
    text.replace('\\', "\\\\").replace('"', "\\\"")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replies() {
        let raw = b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\nX-A: b\r\n\r\nhello!";
        let reply = parse_response(raw).unwrap();
        assert_eq!(reply.status, 200);
        assert_eq!(reply.body, "hello");
        assert_eq!(reply.header("x-a"), Some("b"));
        let chunked = b"HTTP/1.1 404 Not Found\r\nTransfer-Encoding: chunked\r\n\r\n3\r\nabc\r\n2\r\nde\r\n0\r\n\r\n";
        let reply = parse_response(chunked).unwrap();
        assert_eq!(reply.status, 404);
        assert_eq!(reply.body, "abcde");
    }
}
