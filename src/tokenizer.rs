//! Splits English text into words and punctuation marks, and normalizes negations and
//! contractions (the port of Tokenizer.java). Major functions: [`tokenize`], [`normalize`],
//! [`key`]. Used by the grammar, the templates, WordNet and the parser.

use crate::jre::regex::Regex;
use crate::jre::{jstr, regex};

const EDGE_PUNCT: &str = ".;:!?\"";

//=======================================
/// Split a text into tokens: words, with commas, parentheses and the final punctuation
/// split off (and dropped, for full stops and the like); a SUO-KIF variable such as ?WHO
/// stays one token.
///
/// * `text` - the text
///
/// Returns the tokens.
pub fn tokenize(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let variable = Regex::cached(r#"(\?[A-Za-z][A-Za-z0-9_-]*)([.,;:!?"]*)"#);
    let text = fold(text);
    for raw in regex::split(jstr::trim(&text), r"\s+") {
        if let Some(caps) = if raw.starts_with('?') { variable.full_captures(&raw) } else { None } {
            out.push(caps.group(1).to_string());
            if caps.group(2) == "," {
                out.push(",".to_string());
            }
            continue;
        }
        let mut word = strip(&raw).to_string();
        let mut tail: Vec<String> = Vec::new();
        let mut changed = true;
        while changed && !word.is_empty() {
            changed = false;
            if word.chars().count() > 1 && word.starts_with('(') {
                out.push("(".to_string());
                word = word[1..].to_string();
                changed = true;
            }
            if !word.is_empty() && word.ends_with(',') {
                tail.insert(0, ",".to_string());
                word.pop();
                changed = true;
            }
            if word.chars().count() > 1 && word.ends_with(')') && !word.contains('(') {
                tail.insert(0, ")".to_string());
                word.pop();
                changed = true;
            }
            word = strip(&word).to_string();
        }
        if !word.is_empty() {
            // a number glued to its unit: "39C" -> "39" "C", "2cm" -> "2" "cm"
            match Regex::cached(r"(?i)(\d+(?:\.\d+)?)(c|f|cm|mm|km|kg|mg|mcg|ug|ml|lb|lbs)").full_captures(&word) {
                Some(caps) => {
                    out.push(caps.group(1).to_string());
                    out.push(caps.group(2).to_string());
                }
                None => out.push(word),
            }
        }
        out.extend(tail);
    }
    join_ages(out)
}

//=======================================
/// Fold typographic characters to ASCII: curly apostrophes and quotes, dashes and the
/// minus sign, the multiplication and micro signs, and spaces other than the ASCII one;
/// a degree sign before C or F is dropped ("39\u{b0}C" -> "39 C"), and another becomes
/// " degrees ".
///
/// * `text` - the text
///
/// Returns the text in ASCII where these characters were.
pub fn fold(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\u{2018}' | '\u{2019}' | '\u{201B}' | '\u{2032}' | '\u{00B4}' => out.push('\''),
            '\u{201C}' | '\u{201D}' | '\u{201E}' | '\u{2033}' => out.push('"'),
            '\u{2010}'..='\u{2015}' | '\u{2212}' => out.push('-'),
            '\u{00D7}' => out.push('x'),
            '\u{00B5}' | '\u{03BC}' => out.push('u'),
            '\u{00A0}' | '\u{2002}'..='\u{200A}' | '\u{202F}' => out.push(' '),
            '\u{00B0}' => match chars.peek() {
                Some('C' | 'F' | 'c' | 'f') => out.push(' '),
                _ => out.push_str(" degrees "),
            },
            other => out.push(other),
        }
    }
    out
}

//=======================================
/// Join an attributive age written with spaces into one hyphenated word: "45 year old",
/// "45-year old" and "45 year-old" become "45-year-old". The unit must be singular, as in
/// an attributive age, so "Mary is 45 years old" is unchanged.
///
/// * `tokens` - the tokens
///
/// Returns the tokens.
fn join_ages(tokens: Vec<String>) -> Vec<String> {
    let unit = |word: &str| matches!(word, "hour" | "day" | "week" | "month" | "year");
    let mut out: Vec<String> = Vec::with_capacity(tokens.len());
    let mut i = 0;
    while i < tokens.len() {
        let low: Vec<String> = tokens[i..tokens.len().min(i + 3)].iter().map(|t| jstr::lower(t)).collect();
        let joined = match low.as_slice() {
            [n, u, old, ..] if old == "old" && unit(u) && number_value(n).is_some() => Some((format!("{}-{}-old", tokens[i], u), 3)),
            [nu, old, ..] if old == "old" && nu.rsplit_once('-').is_some_and(|(n, u)| unit(u) && number_value(n).is_some()) => Some((format!("{}-old", tokens[i]), 2)),
            [n, uo, ..] if uo.strip_suffix("-old").is_some_and(unit) && number_value(n).is_some() => Some((format!("{}-{}", tokens[i], low[1]), 2)),
            _ => None,
        };
        match joined {
            Some((word, used)) => {
                out.push(word);
                i += used;
            }
            None => {
                out.push(tokens[i].clone());
                i += 1;
            }
        }
    }
    out
}

//=======================================
/// The age a hyphenated attributive age states ("45-year-old", "eight-year-old",
/// "seventy-one-year-old", "15-day-old", "1.5-year-old").
///
/// * `word` - the word, in lower case
///
/// Returns (number, SUMO duration unit), or None.
pub fn age_of(word: &str) -> Option<(String, &'static str)> {
    let rest = word.strip_suffix("-old")?;
    let (number, unit) = rest.rsplit_once('-')?;
    let unit = match unit.strip_suffix('s').unwrap_or(unit) {
        "hour" => "HourDuration",
        "day" => "DayDuration",
        "week" => "WeekDuration",
        "month" => "MonthDuration",
        "year" => "YearDuration",
        _ => return None,
    };
    Some((number_value(number)?, unit))
}

//=======================================
/// The value of a number written in digits ("45", "1.5") or in words, zero to
/// ninety-nine ("eight", "seventy-one").
///
/// * `word` - the number, in lower case
///
/// Returns the value as SUO-KIF writes it, or None.
pub fn number_value(word: &str) -> Option<String> {
    const ONES: [&str; 20] = [
        "zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve", "thirteen", "fourteen", "fifteen", "sixteen", "seventeen", "eighteen", "nineteen",
    ];
    const TENS: [&str; 8] = ["twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety"];
    if regex::matches(word, "\\d+(\\.\\d+)?") {
        return Some(word.to_string());
    }
    if let Some(n) = ONES.iter().position(|w| *w == word) {
        return Some(n.to_string());
    }
    let (tens, ones) = match word.split_once('-') {
        Some((tens, ones)) => (tens, ONES[1..10].iter().position(|w| *w == ones)? + 1),
        None => (word, 0),
    };
    let tens = TENS.iter().position(|w| *w == tens)?;
    Some((20 + 10 * tens + ones).to_string())
}

//=======================================
/// Tokenize a text and give the normalized lower-case form of each token.
///
/// * `text` - the text
///
/// Returns the normalized tokens.
pub fn tokenize_lower(text: &str) -> Vec<String> {
    normalize(&tokenize(text)).into_iter().map(|(_, lower)| lower).collect()
}

//=======================================
/// Normalize tokens as templates are written: "don't" and "do not" become "doesn't",
/// "didn't" stays, "wasn't" becomes "was not", "won't" and "will not" become "will not"
/// ("will not be" becomes "will be not"), "isn't" "is not", "I'm" "I am".
///
/// * `tokens` - the tokens
///
/// Returns (original word, normalized lower-case form) for each token, as many as there
/// are after the changes.
pub fn normalize(tokens: &[String]) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    let pair = |a: &str, b: &str| (a.to_string(), b.to_string());
    let mut index = 0;
    while index < tokens.len() {
        let word = &tokens[index];
        let lower = word.to_lowercase().replace('’', "'");
        let next = tokens.get(index + 1).map(|t| t.to_lowercase()).unwrap_or_default();
        match lower.as_str() {
            "don't" | "doesn't" => out.push(pair(word, "doesn't")),
            "didn't" => out.push(pair(word, "didn't")),
            "do" | "does" | "did" => {
                if next == "not" {
                    out.push(pair(word, if lower == "did" { "didn't" } else { "doesn't" }));
                    index += 1;
                } else {
                    out.push(pair(word, &lower));
                }
            }
            "wasn't" => { out.push(pair("was", "was")); out.push(pair("not", "not")); }
            "weren't" => { out.push(pair("were", "were")); out.push(pair("not", "not")); }
            "won't" | "will" => {
                let neg = lower == "won't" || next == "not";
                let skip = if lower == "will" && next == "not" { 1 } else { 0 };
                let after = tokens.get(index + 1 + skip).map(|t| t.to_lowercase()).unwrap_or_default();
                out.push(pair(word, "will"));
                if neg && after == "be" {
                    out.push(pair("be", "be"));
                    out.push(pair("not", "not"));
                    index += 1 + skip;
                } else if neg {
                    out.push(pair("not", "not"));
                    index += skip;
                }
            }
            "isn't" => { out.push(pair("is", "is")); out.push(pair("not", "not")); }
            "aren't" => { out.push(pair("are", "are")); out.push(pair("not", "not")); }
            "i'm" => { out.push(pair("I", "i")); out.push(pair("am", "am")); }
            _ => out.push(pair(word, &lower)),
        }
        index += 1;
    }
    out
}

//=======================================
/// Remove punctuation (. ; : ! ? and quotes) from both ends of a word.
///
/// * `text` - the word
///
/// Returns the word without it.
pub fn strip(text: &str) -> &str {
    text.trim_matches(|c: char| EDGE_PUNCT.contains(c))
}

//=======================================
/// The lookup key of some words: joined with spaces, in lower case.
///
/// * `words` - the words
///
/// Returns the key.
pub fn key(words: &[String]) -> String {
    words.join(" ").to_lowercase()
}

//=======================================
/// Print the command line interface.
pub fn show_help() {
    println!("Tokenizer class: split English text into words and punctuation marks");
    println!("  options (with a leading '-'):");
    println!("  h - show this help screen");
    println!("  t \"<text>\" - print the tokens of the text, one per line");
    println!("  n \"<text>\" - print each token with its lower-case normalized form");
    println!("  k \"<text>\" - print the lookup key of the text");
}

//=======================================
/// Run the command line interface: see [`show_help`].
///
/// * `args` - the option and its arguments
///
/// Returns the exit status.
pub fn main(args: &[String]) -> Result<i32, String> {
    if args.len() < 2 || args[0] == "-h" {
        show_help();
        return Ok(0);
    }
    let text = args[1..].join(" ");
    match args[0].as_str() {
        "-t" => tokenize(&text).iter().for_each(|token| println!("{}", token)),
        "-n" => normalize(&tokenize(&text)).iter().for_each(|(word, lower)| println!("{}\t{}", word, lower)),
        "-k" => println!("{}", key(&tokenize(&text))),
        _ => show_help(),
    }
    Ok(0)
}
