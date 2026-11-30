//! Minimal JSON quoting and reading, for the language model servers and sigma-rs's reports
//! (the port of Json.java). Objects keep the order of their keys. Major items: [`quote`],
//! [`parse`], [`Value`], [`Value::get`]. Used by `llm_client`, `frontier`, `sigma_rs` and `chat`.

use crate::jre::jfmt;
use crate::jre::jmap::JMap;

/// A JSON value. Numbers are doubles, as in the Java version.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<Value>),
    Obj(Vec<(String, Value)>),
}

/// One step of a path into a value: an object key or an array index.
pub enum Step<'a> {
    Key(&'a str),
    Index(usize),
}

impl Value {
    //=======================================
    /// Follow a path of keys and indexes into the value.
    ///
    /// * `path` - the steps
    ///
    /// Returns the value at the end, or None if a step is missing.
    pub fn get(&self, path: &[Step]) -> Option<&Value> {
        let mut current = self;
        for step in path {
            current = match (step, current) {
                (Step::Key(key), Value::Obj(entries)) => &entries.iter().rev().find(|(name, _)| name == key)?.1,
                (Step::Index(index), Value::Arr(items)) => items.get(*index)?,
                _ => return None,
            };
        }
        Some(current)
    }

    //=======================================
    /// The value of a key of an object.
    ///
    /// * `key` - the key
    ///
    /// Returns the value, or None.
    pub fn key(&self, key: &str) -> Option<&Value> {
        self.get(&[Step::Key(key)])
    }

    //=======================================
    /// The value as a string.
    ///
    /// Returns the string, or None if it is not one.
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::Str(text) => Some(text),
            _ => None,
        }
    }

    //=======================================
    /// The value as a number.
    ///
    /// Returns the number, or None.
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Value::Num(number) => Some(*number),
            _ => None,
        }
    }

    //=======================================
    /// The value as an array.
    ///
    /// Returns the items, or None.
    pub fn as_array(&self) -> Option<&Vec<Value>> {
        match self {
            Value::Arr(items) => Some(items),
            _ => None,
        }
    }

    //=======================================
    /// The value as an object, keyed in order.
    ///
    /// Returns the map, or None.
    pub fn as_object(&self) -> Option<JMap<String, Value>> {
        match self {
            Value::Obj(entries) => {
                let mut map = JMap::linked();
                for (key, value) in entries {
                    map.insert(key.clone(), value.clone());
                }
                Some(map)
            }
            _ => None,
        }
    }
}

impl std::fmt::Display for Value {
    //=======================================
    /// Write the value as Java's toString of the parsed value does: {a=[1.0, 2.0]}.
    ///
    /// * `out` - the formatter
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Value::Null => write!(out, "null"),
            Value::Bool(flag) => write!(out, "{}", flag),
            Value::Num(number) => write!(out, "{}", jfmt::double(*number)),
            Value::Str(text) => write!(out, "{}", text),
            Value::Arr(items) => {
                write!(out, "[")?;
                for (index, item) in items.iter().enumerate() {
                    if index > 0 {
                        write!(out, ", ")?;
                    }
                    write!(out, "{}", item)?;
                }
                write!(out, "]")
            }
            Value::Obj(entries) => {
                write!(out, "{{")?;
                let map = self.as_object().unwrap();
                for (index, (key, value)) in map.iter().enumerate() {
                    if index > 0 {
                        write!(out, ", ")?;
                    }
                    write!(out, "{}={}", key, value)?;
                }
                let _ = entries;
                write!(out, "}}")
            }
        }
    }
}

//=======================================
/// Write a text as a JSON string literal.
///
/// * `text` - the text
///
/// Returns the literal, with quotes.
pub fn quote(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            _ if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            _ => out.push(c),
        }
    }
    out.push('"');
    out
}

/// The reader of a JSON text.
struct Reader {
    chars: Vec<char>,
    pos: usize,
}

impl Reader {
    //=======================================
    /// Skip whitespace.
    fn ws(&mut self) {
        while self.pos < self.chars.len() && crate::jre::jstr::is_whitespace(self.chars[self.pos]) {
            self.pos += 1;
        }
    }

    //=======================================
    /// The next character, moving past it.
    ///
    /// Returns it, or an error at the end.
    fn next(&mut self) -> Result<char, String> {
        let c = *self.chars.get(self.pos).ok_or("unexpected end of JSON")?;
        self.pos += 1;
        Ok(c)
    }

    //=======================================
    /// Decide whether the text continues with a word.
    ///
    /// * `word` - the word
    ///
    /// Returns true if it does.
    fn starts_with(&self, word: &str) -> bool {
        word.chars().enumerate().all(|(k, c)| self.chars.get(self.pos + k) == Some(&c))
    }

    //=======================================
    /// Read a value.
    ///
    /// Returns it, or a description of the error.
    fn value(&mut self) -> Result<Value, String> {
        let Some(&c) = self.chars.get(self.pos) else { return Err("unexpected end of JSON".into()) };
        match c {
            '{' => self.object(),
            '[' => self.array(),
            '"' => Ok(Value::Str(self.string()?)),
            _ if self.starts_with("true") => { self.pos += 4; Ok(Value::Bool(true)) }
            _ if self.starts_with("false") => { self.pos += 5; Ok(Value::Bool(false)) }
            _ if self.starts_with("null") => { self.pos += 4; Ok(Value::Null) }
            _ => {
                let start = self.pos;
                while self.pos < self.chars.len() && "+-0123456789.eE".contains(self.chars[self.pos]) {
                    self.pos += 1;
                }
                if start == self.pos {
                    return Err(format!("bad JSON at {}", self.pos));
                }
                let text: String = self.chars[start..self.pos].iter().collect();
                text.parse::<f64>().map(Value::Num).map_err(|_| format!("bad number in JSON: {}", text))
            }
        }
    }

    //=======================================
    /// Read an object.
    ///
    /// Returns it, or a description of the error.
    fn object(&mut self) -> Result<Value, String> {
        let mut entries = Vec::new();
        self.pos += 1;
        self.ws();
        if self.chars.get(self.pos) == Some(&'}') {
            self.pos += 1;
            return Ok(Value::Obj(entries));
        }
        loop {
            self.ws();
            let key = self.string()?;
            self.ws();
            if self.next()? != ':' {
                return Err(format!("expected : in JSON at {}", self.pos));
            }
            self.ws();
            let value = self.value()?;
            match entries.iter_mut().find(|(name, _): &&mut (String, Value)| *name == key) {
                Some(entry) => entry.1 = value,          // as Java's LinkedHashMap.put: the key keeps its place
                None => entries.push((key, value)),
            }
            self.ws();
            match self.next()? {
                '}' => return Ok(Value::Obj(entries)),
                ',' => {}
                _ => return Err(format!("expected , or }} in JSON at {}", self.pos)),
            }
        }
    }

    //=======================================
    /// Read an array.
    ///
    /// Returns it, or a description of the error.
    fn array(&mut self) -> Result<Value, String> {
        let mut items = Vec::new();
        self.pos += 1;
        self.ws();
        if self.chars.get(self.pos) == Some(&']') {
            self.pos += 1;
            return Ok(Value::Arr(items));
        }
        loop {
            self.ws();
            items.push(self.value()?);
            self.ws();
            match self.next()? {
                ']' => return Ok(Value::Arr(items)),
                ',' => {}
                _ => return Err(format!("expected , or ] in JSON at {}", self.pos)),
            }
        }
    }

    //=======================================
    /// Read a string literal.
    ///
    /// Returns its text, or a description of the error.
    fn string(&mut self) -> Result<String, String> {
        if self.chars.get(self.pos) != Some(&'"') {
            return Err(format!("expected a string in JSON at {}", self.pos));
        }
        self.pos += 1;
        let mut out = String::new();
        loop {
            let c = self.next()?;
            if c == '"' {
                return Ok(out);
            }
            if c != '\\' {
                out.push(c);
                continue;
            }
            match self.next()? {
                'n' => out.push('\n'),
                't' => out.push('\t'),
                'r' => out.push('\r'),
                'b' => out.push('\u{8}'),
                'f' => out.push('\u{c}'),
                'u' => {
                    let hex: String = self.chars.get(self.pos..self.pos + 4).ok_or("bad \\u escape in JSON")?.iter().collect();
                    self.pos += 4;
                    let mut code = u32::from_str_radix(&hex, 16).map_err(|_| "bad \\u escape in JSON")?;
                    if (0xD800..0xDC00).contains(&code) && self.starts_with("\\u") {
                        let low: String = self.chars.get(self.pos + 2..self.pos + 6).unwrap_or(&[]).iter().collect();
                        if let Ok(low) = u32::from_str_radix(&low, 16) {
                            if (0xDC00..0xE000).contains(&low) {
                                code = 0x10000 + ((code - 0xD800) << 10) + (low - 0xDC00);
                                self.pos += 6;
                            }
                        }
                    }
                    out.push(char::from_u32(code).unwrap_or('\u{FFFD}'));
                }
                other => out.push(other),
            }
        }
    }
}

//=======================================
/// Read a JSON text.
///
/// * `text` - the text
///
/// Returns the value, or a description of what is wrong.
pub fn parse(text: &str) -> Result<Value, String> {
    let mut reader = Reader { chars: text.chars().collect(), pos: 0 };
    reader.ws();
    let value = reader.value()?;
    reader.ws();
    if reader.pos != reader.chars.len() {
        return Err(format!("trailing characters in JSON at {}", reader.pos));
    }
    Ok(value)
}

//=======================================
/// Print the command line interface.
pub fn show_help() {
    println!("Json class: quote strings as JSON and read JSON text");
    println!("  options (with a leading '-'):");
    println!("  h - show this help screen");
    println!("  q \"<text>\" - print the text as a JSON string literal");
    println!("  p '<json>' - read the JSON text and print the value read");
    println!("  g '<json>' <key or index>... - print the value at the path of keys and indexes");
}

//=======================================
/// Run the command line interface: see [`show_help`].
///
/// * `args` - the option and its arguments
///
/// Returns the exit status, or an error message.
pub fn main(args: &[String]) -> Result<i32, String> {
    if args.len() < 2 || args[0] == "-h" {
        show_help();
        return Ok(0);
    }
    match args[0].as_str() {
        "-q" => println!("{}", quote(&args[1..].join(" "))),
        "-p" => println!("{}", parse(&args[1])?),
        "-g" => {
            let value = parse(&args[1])?;
            let steps: Vec<Step> = args[2..]
                .iter()
                .map(|arg| if crate::jre::regex::matches(arg, r"\d+") { Step::Index(arg.parse().unwrap()) } else { Step::Key(arg) })
                .collect();
            match value.get(&steps) {
                Some(found) => println!("{}", found),
                None => println!("null"),
            }
        }
        _ => show_help(),
    }
    Ok(0)
}
