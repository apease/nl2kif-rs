//! Chat with a large language model: a local server (Ollama, or an OpenAI-compatible one
//! such as llama.cpp's), a command that reads a prompt and prints a reply, or Frontier model LLM
//! (the provider's API, see [`crate::frontier`]). The port of LlmClient.java.
//!
//! Major items: [`LlmClient`], [`Message`], [`LlmError`], [`of`], [`strip_thinking`]. Used by
//! the simplifier, the translate and chat commands, and wiki2kif.

use crate::http;
use crate::jre::{jstr, regex::Regex};
use crate::json::{self, Step};
use std::io::{Read, Write};
use std::time::{Duration, Instant};

/// One turn of a conversation: its role (system, user, assistant) and its text.
#[derive(Clone, Debug, PartialEq)]
pub struct Message {
    pub role: String,
    pub content: String,
}

impl Message {
    //=======================================
    /// A new message.
    ///
    /// * `role` - system, user or assistant
    /// * `content` - the text
    ///
    /// Returns the message.
    pub fn new(role: &str, content: &str) -> Message {
        Message { role: role.to_string(), content: content.to_string() }
    }
}

/// Why a chat failed: the message, and for the provider's API the reply's status and error
/// type.
#[derive(Clone, Debug)]
pub struct LlmError {
    pub message: String,
    pub status: Option<u16>,
    pub kind: String,
}

impl LlmError {
    //=======================================
    /// An error with a message only.
    ///
    /// * `message` - the message
    ///
    /// Returns the error.
    pub fn new(message: &str) -> LlmError {
        LlmError { message: message.to_string(), status: None, kind: String::new() }
    }

    //=======================================
    /// Whether the account or key cannot be used (not valid, not allowed, no credits).
    ///
    /// Returns true if so.
    pub fn account_problem(&self) -> bool {
        self.status == Some(401) || self.status == Some(403) || (self.status.is_some() && self.message.contains("has no API credits"))
    }
}

impl std::fmt::Display for LlmError {
    //=======================================
    /// Write the message.
    ///
    /// * `f` - the formatter
    ///
    /// Returns the result of writing.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.message)
    }
}

/// A language model to chat with.
pub trait LlmClient {
    //=======================================
    /// Send a conversation and get the model's reply.
    ///
    /// * `conversation` - the turns so far
    ///
    /// Returns the reply, or why it failed.
    fn chat(&mut self, conversation: &[Message]) -> Result<String, LlmError>;

    //=======================================
    /// Describe the client, for messages.
    ///
    /// Returns the description.
    fn describe(&self) -> String;
}

//=======================================
/// A client by its specification: ollama:MODEL, openai:MODEL, command:CMD or frontier:MODEL.
///
/// * `spec` - the specification
/// * `url` - the server's address, or None for the default
/// * `timeout` - how long to wait for a reply
///
/// Returns the client, or an error for an unknown kind.
pub fn of(spec: &str, url: Option<&str>, timeout: Duration) -> Result<Box<dyn LlmClient>, String> {
    let (kind, rest) = match spec.find(':') {
        Some(colon) => (&spec[..colon], &spec[colon + 1..]),
        None => (spec, ""),
    };
    match jstr::lower(kind).as_str() {
        "ollama" => Ok(Box::new(Http::new(HttpKind::Ollama, if rest.is_empty() { "llama3.1:8b" } else { rest }, url.unwrap_or("http://localhost:11434"), timeout))),
        "openai" => Ok(Box::new(Http::new(HttpKind::OpenAi, if rest.is_empty() { "local-model" } else { rest }, url.unwrap_or("http://localhost:8080"), timeout))),
        "command" => {
            if jstr::is_blank(rest) {
                return Err("command: needs a command line".to_string());
            }
            Ok(Box::new(Command { command: rest.to_string(), timeout }))
        }
        "frontier" | "claude" => Ok(Box::new(crate::frontier::FrontierLlm::new(Some(rest), url, timeout, None))),
        _ => Err(format!("unknown LLM kind \"{}\": use ollama:MODEL, openai:MODEL, command:CMD or frontier:MODEL", kind)),
    }
}

//=======================================
/// A reply without a <think>...</think> section, trimmed.
///
/// * `text` - the reply
///
/// Returns the text.
pub fn strip_thinking(text: &str) -> String {
    jstr::trim(&Regex::cached("(?s)<think>.*?</think>").replace_all(text, "")).to_string()
}

//=======================================
/// The JSON array of a conversation's messages.
///
/// * `conversation` - the messages
///
/// Returns the JSON.
fn messages(conversation: &[Message]) -> String {
    let items: Vec<String> = conversation.iter().map(|m| format!("{{\"role\":{},\"content\":{}}}", json::quote(&m.role), json::quote(&m.content))).collect();
    format!("[{}]", items.join(","))
}

/// The kind of HTTP server.
#[derive(Clone, Copy, PartialEq)]
enum HttpKind {
    Ollama,
    OpenAi,
}

/// A model behind an HTTP server on this machine (Ollama, or an OpenAI-compatible one).
struct Http {
    kind: HttpKind,
    model: String,
    url: String,
    timeout: Duration,
}

impl Http {
    //=======================================
    /// A client of a server.
    ///
    /// * `kind` - the kind of server
    /// * `model` - the model's name
    /// * `url` - the server's address
    /// * `timeout` - how long to wait for a reply
    ///
    /// Returns the client.
    fn new(kind: HttpKind, model: &str, url: &str, timeout: Duration) -> Http {
        Http { kind, model: model.to_string(), url: url.strip_suffix('/').unwrap_or(url).to_string(), timeout }
    }

    //=======================================
    /// POST a body to a path of the server.
    ///
    /// * `path` - the path
    /// * `body` - the JSON body
    /// * `headers` - extra headers
    ///
    /// Returns the parsed reply, or why it failed.
    fn post(&self, path: &str, body: &str, headers: &[(String, String)]) -> Result<json::Value, LlmError> {
        let reply = http::post(&format!("{}{}", self.url, path), body, headers, self.timeout, Duration::from_secs(10)).map_err(|failure| match failure {
            http::Failure::Connect(_) => LlmError::new(&format!("no LLM server at {} (is it running?)", self.url)),
            http::Failure::Other(text) => LlmError::new(&text),
        })?;
        if reply.status / 100 != 2 {
            let short: String = reply.body.chars().take(300).collect();
            return Err(LlmError::new(&format!("LLM server {}{} answered {}: {}", self.url, path, reply.status, short)));
        }
        json::parse(&reply.body).map_err(|e| LlmError::new(&e))
    }
}

impl LlmClient for Http {
    //=======================================
    /// Send a conversation (temperature 0) and get the reply.
    ///
    /// * `conversation` - the turns
    ///
    /// Returns the reply, or why it failed.
    fn chat(&mut self, conversation: &[Message]) -> Result<String, LlmError> {
        match self.kind {
            HttpKind::Ollama => {
                let body = format!("{{\"model\":{},\"stream\":false,\"options\":{{\"temperature\":0}},\"messages\":{}}}", json::quote(&self.model), messages(conversation));
                let reply = self.post("/api/chat", &body, &[])?;
                let text = reply.get(&[Step::Key("message"), Step::Key("content")]).and_then(|v| v.as_str()).ok_or_else(|| LlmError::new("unexpected reply from Ollama"))?;
                Ok(strip_thinking(text))
            }
            HttpKind::OpenAi => {
                let body = format!("{{\"model\":{},\"temperature\":0,\"messages\":{}}}", json::quote(&self.model), messages(conversation));
                let headers = match std::env::var("LLM_API_KEY") {
                    Ok(key) if !jstr::is_blank(&key) => vec![("Authorization".to_string(), format!("Bearer {}", key))],
                    _ => Vec::new(),
                };
                let reply = self.post("/v1/chat/completions", &body, &headers)?;
                let text = reply
                    .get(&[Step::Key("choices"), Step::Index(0), Step::Key("message"), Step::Key("content")])
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| LlmError::new(&format!("unexpected reply from {}", self.url)))?;
                Ok(strip_thinking(text))
            }
        }
    }

    //=======================================
    /// Describe the client.
    ///
    /// Returns the description.
    fn describe(&self) -> String {
        match self.kind {
            HttpKind::Ollama => format!("Ollama {} at {}", self.model, self.url),
            HttpKind::OpenAi => format!("OpenAI-compatible server {} (model {})", self.url, self.model),
        }
    }
}

/// A command that reads the prompt on its input and prints the reply.
struct Command {
    command: String,
    timeout: Duration,
}

impl LlmClient for Command {
    //=======================================
    /// Run the command with the conversation as a prompt ending "Output:".
    ///
    /// * `conversation` - the turns
    ///
    /// Returns what follows the last "Output:" in its output (or all of it).
    fn chat(&mut self, conversation: &[Message]) -> Result<String, LlmError> {
        let mut prompt = String::new();
        for message in conversation {
            match message.role.as_str() {
                "system" => prompt.push_str(&format!("{}\n\n", message.content)),
                "user" => prompt.push_str(&format!("{}\n", message.content)),
                _ => prompt.push_str(&format!("Output: {}\n\n", message.content)),
            }
        }
        prompt.push_str("Output:");
        let mut child = std::process::Command::new("sh")
            .arg("-c")
            .arg(&self.command)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null())
            .spawn()
            .map_err(|e| LlmError::new(&e.to_string()))?;
        // read the output while the prompt is written, so that neither side waits for the other
        let mut stdout = child.stdout.take().unwrap();
        let reader = std::thread::spawn(move || {
            let mut out = Vec::new();
            let _ = stdout.read_to_end(&mut out);
            out
        });
        if let Some(mut stdin) = child.stdin.take() {
            // the program need not read the prompt (a fixed reply): it may have closed its input
            let _ = stdin.write_all(prompt.as_bytes());
        }
        let start = Instant::now();
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) => {
                    if start.elapsed() > self.timeout {
                        let _ = child.kill();
                        let _ = child.wait();
                        return Err(LlmError::new(&format!("LLM command timed out after {} s", self.timeout.as_secs())));
                    }
                    std::thread::sleep(Duration::from_millis(5));
                }
                Err(error) => return Err(LlmError::new(&error.to_string())),
            }
        };
        let out = reader.join().unwrap_or_default();
        let code = status.code().unwrap_or_else(|| {
            #[cfg(unix)]
            {
                use std::os::unix::process::ExitStatusExt;
                128 + status.signal().unwrap_or(0)
            }
            #[cfg(not(unix))]
            {
                1
            }
        });
        if code != 0 {
            return Err(LlmError::new(&format!("LLM command exited with status {}", code)));
        }
        let text = strip_thinking(&String::from_utf8_lossy(&out));
        // a program that echoes its prompt: keep what follows the last "Output:"
        Ok(match text.rfind("Output:") {
            Some(pos) => jstr::trim(&text[pos + 7..]).to_string(),
            None => text,
        })
    }

    //=======================================
    /// Describe the client.
    ///
    /// Returns the description.
    fn describe(&self) -> String {
        format!("command {}", self.command)
    }
}

//=======================================
/// Print the options.
pub fn show_help() {
    println!("LlmClient interface: chat with a large language model running on this machine");
    println!("  options (with a leading '-'):");
    println!("  h - show this help screen");
    println!("  d <spec> - describe the client a specification gives");
    println!("      (ollama:MODEL, openai:MODEL, command:CMD or frontier:MODEL)");
    println!("  c <spec> \"<message>\" - send one user message and print the reply");
    println!("  s \"<text>\" - print the text without a <think>...</think> section");
}

//=======================================
/// The command line: describe a client, chat once, or strip thinking.
///
/// * `args` - the arguments
///
/// Returns the exit status, or an error message.
pub fn main(args: &[String]) -> Result<i32, String> {
    if args.len() < 2 || args[0] == "-h" {
        show_help();
        return Ok(0);
    }
    match args[0].as_str() {
        "-d" => println!("{}", of(&args[1], None, Duration::from_secs(120))?.describe()),
        "-c" => {
            if args.len() < 3 {
                show_help();
                return Ok(0);
            }
            let mut client = of(&args[1], None, Duration::from_secs(120))?;
            println!("{}", client.chat(&[Message::new("user", &args[2])]).map_err(|e| e.message)?);
        }
        "-s" => println!("{}", strip_thinking(&args[1])),
        _ => show_help(),
    }
    Ok(0)
}
