//! Frontier model LLM, as the simplifier instead of the local model, with the user's
//! authorization (the port of Frontier.java): asking for and recording consent and an API
//! key, the Frontier model LLM client (the provider's Messages API), the token budget its replies' rate
//! limit headers give (notices at 50%, 75% and 90% used with the reset time; the local
//! model at 95% until the reset), and clear explanations of API errors.
//!
//! Major items: [`FrontierLlm`], [`Budget`], [`Budgeted`], [`Settings`], [`client`], [`check`].
//! Used by the translate and chat commands, start.sh and wiki2kif.sh (`nl2kif Frontier -c`).

use crate::jre::jstr;
use crate::jre::time;
use crate::json::{self, Step, Value};
use crate::llm_client::{self, LlmClient, LlmError, Message};
use std::io::{BufRead, Write};
use std::path::PathBuf;
use std::time::Duration;

pub const DEFAULT_MODEL: &str = "claude-sonnet-5-5";
pub const DEFAULT_URL: &str = "https://api.anthropic.com";
pub const NOTICE_LEVELS: [i32; 3] = [50, 75, 90];
pub const SWITCH_LEVEL: i32 = 95;
pub const KEYS_PAGE: &str = "https://platform.claude.com/settings/keys";

//=======================================
/// The folder of NL2KIF's settings: NL2KIF_HOME, or ~/.nl2kif.
///
/// Returns the folder.
pub fn home() -> PathBuf {
    match std::env::var("NL2KIF_HOME") {
        Ok(dir) if !jstr::is_blank(&dir) => PathBuf::from(dir),
        _ => PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| ".".to_string())).join(".nl2kif"),
    }
}

//=======================================
/// The file of the user's answer.
///
/// Returns the path.
pub fn consent_file() -> PathBuf {
    home().join("frontier.properties")
}

//=======================================
/// The file of a kept API key.
///
/// Returns the path.
pub fn key_file() -> PathBuf {
    home().join("anthropic-api-key")
}

//=======================================
/// The API's address: the one given, ANTHROPIC_BASE_URL, or the default.
///
/// * `given` - an address given on the command line, if any
///
/// Returns the address.
pub fn url(given: Option<&str>) -> String {
    if let Some(given) = given.filter(|g| !jstr::is_blank(g)) {
        return given.to_string();
    }
    match std::env::var("ANTHROPIC_BASE_URL") {
        Ok(url) if !jstr::is_blank(&url) => url,
        _ => DEFAULT_URL.to_string(),
    }
}

//=======================================
/// The API key: ANTHROPIC_API_KEY, or the kept key file.
///
/// Returns the key, or None.
pub fn api_key() -> Option<String> {
    if let Ok(key) = std::env::var("ANTHROPIC_API_KEY") {
        if !jstr::is_blank(&key) {
            return Some(jstr::strip(&key).to_string());
        }
    }
    let text = std::fs::read_to_string(key_file()).ok()?;
    let text = jstr::strip(&text);
    if text.is_empty() {
        None
    } else {
        Some(text.to_string())
    }
}

//=======================================
/// Where the API key comes from.
///
/// Returns the environment variable, the key file, or "none".
pub fn key_source() -> String {
    if std::env::var("ANTHROPIC_API_KEY").is_ok_and(|key| !jstr::is_blank(&key)) {
        return "the environment variable ANTHROPIC_API_KEY".to_string();
    }
    if api_key().is_some() {
        key_file().to_string_lossy().to_string()
    } else {
        "none".to_string()
    }
}

//=======================================
/// Read a Java properties file: key=value (or key: value) lines, with backslash escapes.
///
/// * `text` - the file's text
///
/// Returns the (key, value) pairs.
pub fn load_properties(text: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for line in text.lines() {
        let line = line.trim_start();
        if line.is_empty() || line.starts_with('#') || line.starts_with('!') {
            continue;
        }
        let chars: Vec<char> = line.chars().collect();
        let mut cut = chars.len();
        let mut index = 0;
        while index < chars.len() {
            match chars[index] {
                '\\' => index += 1,
                '=' | ':' | ' ' | '\t' => {
                    cut = index;
                    break;
                }
                _ => {}
            }
            index += 1;
        }
        let key: String = chars[..cut].iter().collect();
        let mut rest: String = chars[cut.min(chars.len())..].iter().collect();
        rest = rest.trim_start().to_string();
        if rest.starts_with('=') || rest.starts_with(':') {
            rest = rest[1..].trim_start().to_string();
        }
        let key = unescape(&key);
        let value = unescape(&rest);
        out.retain(|(name, _)| *name != key);
        out.push((key, value));
    }
    out
}

//=======================================
/// Undo a properties file's escapes.
///
/// * `text` - the escaped text
///
/// Returns the text.
fn unescape(text: &str) -> String {
    let mut out = String::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('t') => out.push('\t'),
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('f') => out.push('\u{0C}'),
            Some('u') => {
                let hex: String = chars.by_ref().take(4).collect();
                if let Some(found) = u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32) {
                    out.push(found);
                }
            }
            Some(other) => out.push(other),
            None => {}
        }
    }
    out
}

//=======================================
/// Escape a properties file's value (or key).
///
/// * `text` - the text
///
/// Returns it escaped.
fn escape(text: &str) -> String {
    let mut out = String::new();
    for (index, c) in text.chars().enumerate() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\u{0C}' => out.push_str("\\f"),
            '=' | ':' | '#' | '!' => {
                out.push('\\');
                out.push(c);
            }
            ' ' if index == 0 => out.push_str("\\ "),
            c if (c as u32) < 0x20 || (c as u32) > 0x7e => out.push_str(&format!("\\u{:04X}", c as u32)),
            _ => out.push(c),
        }
    }
    out
}

//=======================================
/// The user's recorded answer.
///
/// Returns the (key, value) pairs (none if there is no answer).
pub fn consent() -> Vec<(String, String)> {
    std::fs::read_to_string(consent_file()).map(|text| load_properties(&text)).unwrap_or_default()
}

//=======================================
/// A property's value.
///
/// * `props` - the properties
/// * `key` - the key
///
/// Returns the value, or None.
fn property<'a>(props: &'a [(String, String)], key: &str) -> Option<&'a str> {
    props.iter().find(|(name, _)| name == key).map(|(_, value)| value.as_str())
}

//=======================================
/// Whether the user has authorized Frontier model LLM.
///
/// Returns true if so.
pub fn authorized() -> bool {
    let props = consent();
    matches!(property(&props, "provider"), Some("frontier") | Some("claude")) && property(&props, "authorized") == Some("yes")
}

//=======================================
/// Record the user's answer. Side effect: writes the consent file.
///
/// * `yes` - whether Frontier model LLM may be used
/// * `model` - the model
///
/// Returns nothing, or an error message.
pub fn record(yes: bool, model: &str) -> Result<(), String> {
    std::fs::create_dir_all(home()).map_err(|e| e.to_string())?;
    let mut text = String::from("#NL2KIF: may sentences be sent to Frontier model LLM to be simplified? Change the answer with: nl2kif Frontier -a (ask again) or -r (revoke)\n");
    text.push_str(&format!("#{}\n", time::format_zoned(time::epoch_now())));
    for (key, value) in [("provider", "frontier"), ("model", model), ("authorized", if yes { "yes" } else { "no" }), ("answered", &time::instant_string(time::epoch_now()))] {
        text.push_str(&format!("{}={}\n", escape(key), escape(value)));
    }
    std::fs::write(consent_file(), text).map_err(|e| format!("{}: {}", consent_file().display(), e))
}

//=======================================
/// Read a line from standard input.
///
/// Returns the line without its end, or None at the end of input.
fn read_line() -> Option<String> {
    let mut line = String::new();
    match std::io::stdin().lock().read_line(&mut line) {
        Ok(0) | Err(_) => None,
        Ok(_) => Some(line.trim_end_matches(['\n', '\r']).to_string()),
    }
}

//=======================================
/// Ask the user whether Frontier model LLM may be used, and for an API key if there is none. Side
/// effect: records the answer (and maybe the key).
///
/// * `model` - the model
///
/// Returns true if Frontier model LLM may be used and there is a key.
pub fn ask_authorization(model: &str) -> Result<bool, String> {
    println!("NL2KIF can use a Frontier model LLM ({}), instead of the local", model);
    println!("model to rewrite sentences its grammar cannot read. If you agree:");
    println!("  - those sentences, with the instructions in data/simplify-prompt.txt, are sent over the");
    println!("    internet to the provider's API ({}), under your API account;", url(None));
    println!("  - the requests are billed to that account at the provider's API prices;");
    println!("  - you are told when 50%, 75% and 90% of the account's token budget for the current period");
    println!("    is used, and when it resets; at 95% NL2KIF uses the local model until it resets.");
    println!("Your answer is kept in {}. To change it later:", consent_file().display());
    println!("  nl2kif Frontier -a   (ask again)    -r   (take it back)");
    print!("Use Frontier model LLM to simplify sentences? [Y/n] ");
    let _ = std::io::stdout().flush();
    let answer = read_line();
    let yes = answer.as_ref().is_some_and(|a| jstr::is_blank(a) || jstr::lower(jstr::strip(a)).starts_with('y'));
    record(yes, model)?;
    if !yes {
        println!("Frontier model LLM will not be used; the local model simplifies sentences.");
        return Ok(false);
    }
    if api_key().is_none() && !ask_key()? {
        println!("No API key, so the local model is used for now. Set ANTHROPIC_API_KEY, or run");
        println!("  nl2kif Frontier -a   again with a key.");
        return Ok(false);
    }
    println!("Frontier model LLM is authorized (key from {}).", key_source());
    Ok(true)
}

//=======================================
/// Ask for an API key (not echoed on a terminal), and whether to keep it.
///
/// Returns true if a key was given and kept.
fn ask_key() -> Result<bool, String> {
    println!("No Anthropic API key was found (ANTHROPIC_API_KEY, or {}).", key_file().display());
    println!("Make one at {} and paste it here, or press Enter to skip.", KEYS_PAGE);
    print!("API key: ");
    let _ = std::io::stdout().flush();
    let terminal = crate::transcript::stdin_is_terminal();
    if terminal {
        let _ = std::process::Command::new("stty").arg("-echo").stdin(std::process::Stdio::inherit()).status();
    }
    let key = read_line();
    if terminal {
        let _ = std::process::Command::new("stty").arg("echo").stdin(std::process::Stdio::inherit()).status();
        println!();
    }
    let Some(key) = key.filter(|k| !jstr::is_blank(k)) else { return Ok(false) };
    let key = jstr::strip(&key).to_string();
    print!("Keep the key in {} (readable only by you)? [Y/n] ", key_file().display());
    let _ = std::io::stdout().flush();
    let keep = read_line();
    if keep.as_ref().is_none_or(|k| jstr::is_blank(k) || jstr::lower(jstr::strip(k)).starts_with('y')) {
        save_key(&key)?;
        println!("Kept in {}.", key_file().display());
        Ok(true)
    } else {
        println!("Not kept: set ANTHROPIC_API_KEY before starting NL2KIF.");
        Ok(false)
    }
}

//=======================================
/// Keep an API key in the key file, readable only by the user.
///
/// * `key` - the key
///
/// Returns nothing, or an error message.
pub fn save_key(key: &str) -> Result<(), String> {
    std::fs::create_dir_all(home()).map_err(|e| e.to_string())?;
    let file = key_file();
    let _ = std::fs::remove_file(&file);
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut out = options.open(&file).map_err(|e| format!("{}: {}", file.display(), e))?;
    writeln!(out, "{}", key).map_err(|e| e.to_string())
}

/// How much of the token budget is used, when it resets, and which limit it is.
#[derive(Clone, Debug, PartialEq)]
pub struct Budget {
    pub used: f64,
    pub reset: Option<i64>,
    pub window: String,
}

impl Budget {
    //=======================================
    /// The percentage used (0 to 100).
    ///
    /// Returns it.
    pub fn percent_used(&self) -> i32 {
        (self.used.clamp(0.0, 1.0) * 100.0 + 1e-9).floor() as i32
    }

    //=======================================
    /// The notice level reached: 0, 50, 75, 90, or 95 (switch to the local model).
    ///
    /// Returns the level.
    pub fn level(&self) -> i32 {
        let percent = self.percent_used();
        if percent >= SWITCH_LEVEL {
            return SWITCH_LEVEL;
        }
        NOTICE_LEVELS.iter().filter(|&&notice| percent >= notice).last().copied().unwrap_or(0)
    }

    //=======================================
    /// The budget in words.
    ///
    /// Returns the description.
    pub fn describe(&self) -> String {
        let percent = self.percent_used();
        format!(
            "Frontier model LLM's token budget ({}): {}% used, {}% left; {}",
            self.window,
            percent,
            100 - percent,
            match self.reset {
                None => "the reset time is not known".to_string(),
                Some(reset) => format!("it resets at {}", time::format_zoned(reset)),
            }
        )
    }

    //=======================================
    /// The budget a reply's headers give: the unified limits of a subscription (the window
    /// the API names, else the most used), else the most used of the token limits.
    ///
    /// * `reply` - the reply
    ///
    /// Returns the budget, or None without such headers.
    pub fn of(reply: &crate::http::Response) -> Option<Budget> {
        if let Some(unified) = Budget::unified(reply) {
            return Some(unified);
        }
        let mut most: Option<Budget> = None;
        for kind in ["tokens", "input-tokens", "output-tokens"] {
            let limit = number(reply, &format!("anthropic-ratelimit-{}-limit", kind));
            let remaining = number(reply, &format!("anthropic-ratelimit-{}-remaining", kind));
            let (Some(limit), Some(remaining)) = (limit, remaining) else { continue };
            if limit <= 0.0 {
                continue;
            }
            let reset = reply.header(&format!("anthropic-ratelimit-{}-reset", kind)).and_then(instant);
            let budget = Budget { used: 1.0 - remaining / limit, reset, window: format!("{} limit", kind.replace('-', " ")) };
            if most.as_ref().is_none_or(|m| budget.used > m.used) {
                most = Some(budget);
            }
        }
        most
    }

    //=======================================
    /// The budget of a subscription's unified limits.
    ///
    /// * `reply` - the reply
    ///
    /// Returns the budget, or None.
    fn unified(reply: &crate::http::Response) -> Option<Budget> {
        let claim = reply.header("anthropic-ratelimit-unified-representative-claim").unwrap_or("");
        let mut chosen: Option<Budget> = None;
        for (short, name, window) in [("5h", "five_hour", "5-hour window"), ("7d", "seven_day", "7-day window")] {
            let Some(used) = number(reply, &format!("anthropic-ratelimit-unified-{}-utilization", short)) else { continue };
            let reset = reply.header(&format!("anthropic-ratelimit-unified-{}-reset", short)).and_then(instant);
            let budget = Budget { used, reset, window: window.to_string() };
            if claim == name {
                return Some(budget);
            }
            if chosen.as_ref().is_none_or(|c| budget.used > c.used) {
                chosen = Some(budget);
            }
        }
        chosen
    }
}

//=======================================
/// A header's number.
///
/// * `reply` - the reply
/// * `name` - the header
///
/// Returns the number, or None.
fn number(reply: &crate::http::Response, name: &str) -> Option<f64> {
    reply.header(name).and_then(|text| jstr::trim(text).parse::<f64>().ok())
}

//=======================================
/// A reset time: seconds since 1970, or RFC 3339.
///
/// * `text` - the text
///
/// Returns seconds since 1970, or None.
pub fn instant(text: &str) -> Option<i64> {
    if jstr::is_blank(text) {
        return None;
    }
    if crate::jre::regex::matches(text, "\\d+(\\.\\d+)?") {
        return text.parse::<f64>().ok().map(|v| v as i64);
    }
    time::parse_instant(text)
}

//=======================================
/// The notice for a budget, if it has reached a level.
///
/// * `budget` - the budget
/// * `has_local` - whether there is a local model to switch to
///
/// Returns the notice, or None.
pub fn notice(budget: &Budget, has_local: bool) -> Option<String> {
    let level = budget.level();
    if level == 0 {
        return None;
    }
    let when = match budget.reset {
        None => String::new(),
        Some(reset) => format!(" It resets at {}.", time::format_zoned(reset)),
    };
    if level >= SWITCH_LEVEL {
        return Some(format!(
            "notice: {}% of Frontier model LLM's token budget ({}) is used, so {}{}",
            budget.percent_used(),
            budget.window,
            if has_local { "the local model is used instead." } else { "Frontier model LLM is not used, and there is no local model to use." },
            if when.is_empty() { String::new() } else { format!("{} Frontier model LLM is used again after that.", when) }
        ));
    }
    Some(format!("notice: {}% of Frontier model LLM's token budget ({}) is used ({}% now).{}", level, budget.window, budget.percent_used(), when))
}

//=======================================
/// Explain an error reply of the provider's API, with what to do about it.
///
/// * `status` - the status
/// * `kind` - the error's type
/// * `message` - the error's message
///
/// Returns the explanation.
pub fn explain(status: u16, kind: &str, message: &str) -> String {
    let what = format!("the provider's API answered {}{}: {}", status, if kind.is_empty() { String::new() } else { format!(" ({})", kind) }, message);
    if jstr::lower(message).contains("credit balance") {
        return format!("{} -- the key works, but its account has no API credits: add credits in the provider's console under Plans & Billing. A chat subscription does not pay for API use.", what);
    }
    match status {
        401 => format!("{} -- the API key is not valid: make a new one at {} and run Frontier -a", what, KEYS_PAGE),
        403 => format!("{} -- the key may not use this model or API: check its workspace in the provider's console", what),
        404 if kind == "not_found_error" => format!("{} -- check the model name (--frontier-model)", what),
        429 | 529 => format!("{} -- the API is busy or the rate limit is reached; the local model is used meanwhile", what),
        _ => what,
    }
}

//=======================================
/// The error of an error reply.
///
/// * `status` - the status
/// * `body` - the reply's body
///
/// Returns the error.
pub fn api_error(status: u16, body: &str) -> LlmError {
    let parsed = json::parse(body).ok();
    let field = |name: &str| -> String {
        match &parsed {
            Some(value) => value.get(&[Step::Key("error"), Step::Key(name)]).and_then(Value::as_str).unwrap_or("").to_string(),
            None => {
                if name == "message" {
                    body.chars().take(300).collect()
                } else {
                    String::new()
                }
            }
        }
    };
    let kind = field("type");
    LlmError { message: explain(status, &kind, &field("message")), status: Some(status), kind }
}

/// Frontier model LLM, through the provider's Messages API.
pub struct FrontierLlm {
    model: String,
    url: String,
    key: Option<String>,
    timeout: Duration,
    last_budget: Option<Budget>,
}

impl FrontierLlm {
    //=======================================
    /// A client of a model.
    ///
    /// * `model` - the model, or None (or empty) for the default
    /// * `url` - the API's address, or None
    /// * `timeout` - how long to wait for a reply
    /// * `key` - the API key, or None for the user's
    ///
    /// Returns the client.
    pub fn new(model: Option<&str>, url: Option<&str>, timeout: Duration, key: Option<String>) -> FrontierLlm {
        let model = model.filter(|m| !jstr::is_blank(m)).unwrap_or(DEFAULT_MODEL).to_string();
        let address = self::url(url);
        FrontierLlm { model, url: address.strip_suffix('/').unwrap_or(&address).to_string(), key: key.or_else(api_key), timeout, last_budget: None }
    }

    //=======================================
    /// The budget of the last reply that had rate limit headers.
    ///
    /// Returns it, or None.
    pub fn last_budget(&self) -> Option<&Budget> {
        self.last_budget.as_ref()
    }

    //=======================================
    /// Send a conversation with a token limit. Side effect: notes the budget the reply
    /// gives.
    ///
    /// * `conversation` - the turns
    /// * `max_tokens` - the most tokens to reply with
    ///
    /// Returns the reply, or why it failed.
    pub fn send(&mut self, conversation: &[Message], max_tokens: usize) -> Result<String, LlmError> {
        let Some(key) = &self.key else {
            return Err(LlmError::new("no Anthropic API key (set ANTHROPIC_API_KEY, or run Frontier -a)"));
        };
        let headers = vec![("x-api-key".to_string(), key.clone()), ("anthropic-version".to_string(), "2023-06-01".to_string())];
        let reply = crate::http::post(&format!("{}/v1/messages", self.url), &self.body(conversation, max_tokens), &headers, self.timeout, Duration::from_secs(15))
            .map_err(|failure| LlmError::new(&format!("cannot reach the provider's API at {}: {}", self.url, failure)))?;
        if let Some(budget) = Budget::of(&reply) {
            self.last_budget = Some(budget);
        }
        if reply.status / 100 != 2 {
            return Err(api_error(reply.status, &reply.body));
        }
        let parsed = json::parse(&reply.body).map_err(|e| LlmError::new(&e))?;
        let Some(blocks) = parsed.key("content").and_then(Value::as_array) else {
            return Err(LlmError::new("unexpected reply from the provider's API"));
        };
        let mut out = String::new();
        for block in blocks {
            if block.key("type").and_then(Value::as_str) == Some("text") {
                if let Some(text) = block.key("text").and_then(Value::as_str) {
                    out.push_str(text);
                }
            }
        }
        Ok(llm_client::strip_thinking(&out))
    }

    //=======================================
    /// The request's body: the system turns as the system prompt, the rest as messages.
    ///
    /// * `conversation` - the turns
    /// * `max_tokens` - the most tokens to reply with
    ///
    /// Returns the JSON.
    fn body(&self, conversation: &[Message], max_tokens: usize) -> String {
        let mut system = String::new();
        let mut messages = Vec::new();
        for message in conversation {
            if message.role == "system" {
                if !system.is_empty() {
                    system.push_str("\n\n");
                }
                system.push_str(&message.content);
                continue;
            }
            messages.push(format!("{{\"role\":{},\"content\":{}}}", json::quote(if message.role == "assistant" { "assistant" } else { "user" }), json::quote(&message.content)));
        }
        format!(
            "{{\"model\":{},\"max_tokens\":{}{},\"messages\":[{}]}}",
            json::quote(&self.model),
            max_tokens,
            if system.is_empty() { String::new() } else { format!(",\"system\":{}", json::quote(&system)) },
            messages.join(",")
        )
    }
}

impl LlmClient for FrontierLlm {
    //=======================================
    /// Send a conversation (1024 tokens at most).
    ///
    /// * `conversation` - the turns
    ///
    /// Returns the reply, or why it failed.
    fn chat(&mut self, conversation: &[Message]) -> Result<String, LlmError> {
        self.send(conversation, 1024)
    }

    //=======================================
    /// Describe the client.
    ///
    /// Returns the description.
    fn describe(&self) -> String {
        format!("Frontier model LLM {} (API at {})", self.model, self.url)
    }
}

//=======================================
/// Query the token budget with a tiny request (a rate limited reply also tells it).
///
/// * `llm` - the client
///
/// Returns the budget, or why it could not be known.
pub fn query(llm: &mut FrontierLlm) -> Result<Budget, LlmError> {
    if let Err(error) = llm.send(&[Message::new("user", "Reply with the word OK.")], 8) {
        if error.status != Some(429) || llm.last_budget().is_none() {
            return Err(error);
        }
    }
    llm.last_budget().cloned().ok_or_else(|| LlmError::new("the API's reply has no rate limit headers"))
}

/// Frontier model LLM with the budget's notices, and the local model when the budget is 95% used or
/// Frontier model LLM fails.
pub struct Budgeted {
    llm: FrontierLlm,
    local: Option<Box<dyn LlmClient>>,
    noticed: i32,
    local_until: Option<i64>,
}

impl Budgeted {
    //=======================================
    /// Frontier model LLM with a fallback.
    ///
    /// * `llm` - the client
    /// * `local` - the local model, if any
    ///
    /// Returns the client.
    pub fn new(llm: FrontierLlm, local: Option<Box<dyn LlmClient>>) -> Budgeted {
        Budgeted { llm, local, noticed: 0, local_until: None }
    }

    //=======================================
    /// Give a budget's notice once per level, and switch to the local model at 95%. Side
    /// effect: prints the notice on standard error.
    ///
    /// * `budget` - the budget, if known
    fn note(&mut self, budget: Option<Budget>) {
        let Some(budget) = budget else { return };
        let level = budget.level();
        if level < self.noticed {
            self.noticed = 0; // the budget has been reset
        }
        if level > self.noticed {
            if let Some(text) = notice(&budget, self.local.is_some()) {
                eprintln!("{}", text);
            }
            self.noticed = level;
        }
        if level >= SWITCH_LEVEL {
            self.local_until = Some(budget.reset.unwrap_or_else(|| time::epoch_now() + 3600));
        }
    }

    //=======================================
    /// Whether Frontier model LLM is used now (again after the budget's reset).
    ///
    /// Returns true if it is.
    fn using_frontier(&mut self) -> bool {
        let Some(until) = self.local_until else { return true };
        if time::epoch_now() < until {
            return false;
        }
        self.local_until = None;
        self.noticed = 0;
        eprintln!("notice: the Frontier model LLM's token budget has reset; Frontier model LLM is used again.");
        true
    }
}

impl LlmClient for Budgeted {
    //=======================================
    /// Send a conversation to Frontier model LLM, or to the local model.
    ///
    /// * `conversation` - the turns
    ///
    /// Returns the reply, or why it failed.
    fn chat(&mut self, conversation: &[Message]) -> Result<String, LlmError> {
        if self.using_frontier() {
            match self.llm.chat(conversation) {
                Ok(reply) => {
                    let budget = self.llm.last_budget().cloned();
                    self.note(budget);
                    return Ok(reply);
                }
                Err(error) => {
                    let budget = self.llm.last_budget().cloned();
                    self.note(budget);
                    match &self.local {
                        None => return Err(error),
                        Some(local) => eprintln!("notice: FrontierLlm failed ({}); using {}", error, local.describe()),
                    }
                }
            }
        }
        match &mut self.local {
            None => Err(LlmError::new(&format!("Frontier model LLM's token budget is {}% used, and there is no local model", SWITCH_LEVEL))),
            Some(local) => local.chat(conversation),
        }
    }

    //=======================================
    /// Describe the client.
    ///
    /// Returns the description.
    fn describe(&self) -> String {
        format!("{}, with {} as the fallback", self.llm.describe(), self.local.as_ref().map_or("no local model".to_string(), |l| l.describe()))
    }
}

/// The frontier options of a command line.
#[derive(Clone, Debug)]
pub struct Settings {
    pub use_frontier: bool,
    pub model: String,
    pub url: Option<String>,
}

impl Default for Settings {
    //=======================================
    /// Frontier model LLM used, with the default model and address.
    ///
    /// Returns the settings.
    fn default() -> Settings {
        Settings { use_frontier: true, model: DEFAULT_MODEL.to_string(), url: None }
    }
}

impl Settings {
    //=======================================
    /// Read a frontier option at a position of the arguments.
    ///
    /// * `args` - the arguments
    /// * `index` - the position
    ///
    /// Returns how many arguments it took (0 if it is not one).
    pub fn parse(&mut self, args: &[String], index: usize) -> usize {
        match args[index].as_str() {
            "--frontier" => {
                self.use_frontier = true;
                1
            }
            "--no-frontier" => {
                self.use_frontier = false;
                1
            }
            "--frontier-model" if index + 1 < args.len() => {
                self.model = args[index + 1].clone();
                self.use_frontier = true;
                2
            }
            "--frontier-url" if index + 1 < args.len() => {
                self.url = Some(args[index + 1].clone());
                2
            }
            _ => 0,
        }
    }
}

//=======================================
/// The simplifier's model: FrontierLlm when it is wanted, authorized and has a key, with the
/// local model as its fallback; else the local model. Side effect: says on standard error
/// why Frontier model LLM is not used.
///
/// * `settings` - the frontier options
/// * `local` - the local model, if any
///
/// Returns the client, or None for no model.
pub fn client(settings: &Settings, local: Option<Box<dyn LlmClient>>) -> Option<Box<dyn LlmClient>> {
    if !settings.use_frontier {
        return local;
    }
    let why = if !authorized() {
        Some("it is not authorized (run: nl2kif Frontier -a)")
    } else if api_key().is_none() {
        Some("there is no API key (set ANTHROPIC_API_KEY, or run Frontier -a)")
    } else {
        None
    };
    if let Some(why) = why {
        eprintln!("note: FrontierLlm is not used because {}; {}", why, local.as_ref().map_or("no sentences are simplified".to_string(), |l| format!("using {}", l.describe())));
        return local;
    }
    Some(Box::new(Budgeted::new(FrontierLlm::new(Some(&settings.model), settings.url.as_deref(), Duration::from_secs(120), None), local)))
}

//=======================================
/// Print the options.
pub fn show_help() {
    println!("Frontier class: use Frontier model LLM, instead of the local model, with the user's authorization");
    println!("  options (with a leading '-'):");
    println!("  h - show this help screen");
    println!("  a [model] - ask the user whether Frontier model LLM may be used (and for an API key if there is none),");
    println!("      and record the answer");
    println!("  r - take the authorization back");
    println!("  s - say whether Frontier model LLM is authorized, and where the API key comes from");
    println!("  c [model] - query Frontier model LLM's token budget, print it with any notice (50%, 75%, 90%) and the");
    println!("      reset time, and print on the last line the model to use: frontier or local (exit");
    println!("      status 0: frontier; 3: 95% used; 4: not authorized or no key; 5: the query failed;");
    println!("      6: the account or key cannot be used, such as an account with no API credits)");
    println!("  n <fraction used> <reset time> - print the notice for a budget (reset: RFC 3339 or seconds)");
    println!("  p [model] \"<message>\" - send one message to Frontier model LLM, print the reply and the budget");
    println!("  The API's address: ANTHROPIC_BASE_URL (default {}); the model's default: {}", DEFAULT_URL, DEFAULT_MODEL);
}

//=======================================
/// The command line: ask, revoke, status, check the budget, a notice, or one message.
///
/// * `args` - the arguments
///
/// Returns the exit status, or an error message.
pub fn main(args: &[String]) -> Result<i32, String> {
    if args.is_empty() || args[0] == "-h" {
        show_help();
        return Ok(0);
    }
    let model = if args.len() > 1 && args[0] != "-n" && args[0] != "-p" { args[1].clone() } else { DEFAULT_MODEL.to_string() };
    match args[0].as_str() {
        "-a" => {
            ask_authorization(&model)?;
        }
        "-r" => {
            record(false, &model)?;
            println!("Frontier model LLM is no longer authorized (recorded in {}).", consent_file().display());
        }
        "-s" => println!("{}", status()),
        "-c" => return Ok(check(&model)),
        "-n" => {
            if args.len() < 3 {
                show_help();
                return Ok(0);
            }
            let used: f64 = args[1].parse().map_err(|_| format!("For input string: \"{}\"", args[1]))?;
            let budget = Budget { used, reset: instant(&args[2]), window: "tokens limit".to_string() };
            println!("{}", notice(&budget, true).unwrap_or_else(|| "no notice".to_string()));
        }
        "-p" => {
            if args.len() < 2 {
                show_help();
                return Ok(0);
            }
            let mut llm = FrontierLlm::new(Some(if args.len() > 2 { &args[1] } else { DEFAULT_MODEL }), None, Duration::from_secs(120), None);
            println!("{}", llm.chat(&[Message::new("user", &args[args.len() - 1])]).map_err(|e| e.message)?);
            if let Some(budget) = llm.last_budget() {
                println!("{}", budget.describe());
            }
        }
        _ => show_help(),
    }
    Ok(0)
}

//=======================================
/// Whether Frontier model LLM is authorized, where the key comes from, and where the answer is kept.
///
/// Returns the lines.
pub fn status() -> String {
    let props = consent();
    let first = if authorized() {
        format!("Frontier model LLM is authorized ({}, answered {})", property(&props, "model").unwrap_or(DEFAULT_MODEL), property(&props, "answered").unwrap_or("?"))
    } else if props.is_empty() {
        "Frontier model LLM has not been asked about (run with -a)".to_string()
    } else {
        format!("Frontier model LLM is not authorized (answered {})", property(&props, "answered").unwrap_or("?"))
    };
    [first, format!("API key: {}", key_source()), format!("answers kept in {}", consent_file().display())].join("\n")
}

//=======================================
/// Check whether Frontier model LLM can be used now: print the budget, any notice, and on the last
/// line frontier or local.
///
/// * `model` - the model
///
/// Returns the exit status: 0 frontier, 3 95% used, 4 not authorized or no key, 5 the
/// query failed, 6 the account or key cannot be used.
pub fn check(model: &str) -> i32 {
    if !authorized() {
        println!("Frontier model LLM is not authorized (run: nl2kif Frontier -a); using the local model");
        println!("local");
        return 4;
    }
    if api_key().is_none() {
        println!("there is no Anthropic API key (set ANTHROPIC_API_KEY, or run Frontier -a); using the local model");
        println!("local");
        return 4;
    }
    let mut llm = FrontierLlm::new(Some(model), None, Duration::from_secs(60), None);
    let budget = match query(&mut llm) {
        Ok(budget) => budget,
        Err(error) => {
            println!("could not query Frontier model LLM's token budget: {}", error);
            println!("the local model is used; once that is fixed, Frontier model LLM is used the next time NL2KIF starts");
            println!("local");
            return if error.account_problem() { 6 } else { 5 };
        }
    };
    println!("{}", budget.describe());
    if let Some(text) = notice(&budget, true) {
        println!("{}", text);
    }
    let ok = budget.level() < SWITCH_LEVEL;
    println!("{}", if ok { "frontier" } else { "local" });
    if ok {
        0
    } else {
        3
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn budgets_and_properties() {
        let budget = Budget { used: 0.76, reset: None, window: "tokens limit".to_string() };
        assert_eq!(budget.level(), 75);
        assert_eq!(budget.percent_used(), 76);
        assert_eq!(Budget { used: 0.951, reset: None, window: String::new() }.level(), 95);
        let props = load_properties("#c\nprovider=frontier\nanswered=2026-11-29T10\\:00\\:00Z\n");
        assert_eq!(property(&props, "answered"), Some("2026-11-29T10:00:00Z"));
        assert_eq!(escape("2026-11-29T10:00:00Z"), "2026-11-29T10\\:00\\:00Z");
        assert!(explain(400, "invalid_request_error", "Your credit balance is too low").contains("no API credits"));
    }
}
