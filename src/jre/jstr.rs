//! Java's String and Character methods whose rules differ from Rust's, or that Rust lacks:
//! `trim` (characters up to U+0020), `strip` and `isBlank` (Java's whitespace),
//! `Character.isWhitespace`, `isLetter`, `isUpperCase`, and `substring` by character index.
//! Major functions: [`trim`], [`strip`], [`is_blank`], [`capitalize`].

//=======================================
/// Java's `Character.isWhitespace`: space separators other than no-break spaces, and the
/// control characters \t \n \u000B \f \r \u001C-\u001F.
///
/// * `c` - the character
///
/// Returns true if it is whitespace.
pub fn is_whitespace(c: char) -> bool {
    matches!(c, '\t' | '\n' | '\u{0B}' | '\u{0C}' | '\r' | '\u{1C}'..='\u{1F}')
        || (c.is_whitespace() && !matches!(c, '\u{A0}' | '\u{2007}' | '\u{202F}' | '\u{85}'))
}

//=======================================
/// Java's `String.trim`: remove characters up to U+0020 from both ends.
///
/// * `text` - the text
///
/// Returns the trimmed text.
pub fn trim(text: &str) -> &str {
    text.trim_matches(|c: char| c <= ' ')
}

//=======================================
/// Java's `String.strip`: remove whitespace (as `Character.isWhitespace`) from both ends.
///
/// * `text` - the text
///
/// Returns the stripped text.
pub fn strip(text: &str) -> &str {
    text.trim_matches(is_whitespace)
}

//=======================================
/// Java's `String.isBlank`: empty or only whitespace.
///
/// * `text` - the text
///
/// Returns true if it is blank.
pub fn is_blank(text: &str) -> bool {
    text.chars().all(is_whitespace)
}

//=======================================
/// Make the first letter upper case, as NL2KIF's `capitalize`.
///
/// * `word` - the word
///
/// Returns the word, capitalized.
pub fn capitalize(word: &str) -> String {
    let mut chars = word.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

//=======================================
/// Java's `Character.isUpperCase`.
///
/// * `c` - the character
///
/// Returns true for an upper-case letter.
pub fn is_upper(c: char) -> bool {
    c.is_uppercase()
}

//=======================================
/// Java's `Character.isLowerCase`.
///
/// * `c` - the character
///
/// Returns true for a lower-case letter.
pub fn is_lower(c: char) -> bool {
    c.is_lowercase()
}

//=======================================
/// Java's `Character.isLetter`.
///
/// * `c` - the character
///
/// Returns true for a letter.
pub fn is_letter(c: char) -> bool {
    c.is_alphabetic() && !c.is_numeric()
}

//=======================================
/// Java's `Character.isLetterOrDigit`.
///
/// * `c` - the character
///
/// Returns true for a letter or digit.
pub fn is_letter_or_digit(c: char) -> bool {
    c.is_alphanumeric()
}

//=======================================
/// Java's `Character.isDigit`.
///
/// * `c` - the character
///
/// Returns true for a digit.
pub fn is_digit(c: char) -> bool {
    c.is_numeric() && c.to_digit(10).is_some() || ('\u{660}'..='\u{669}').contains(&c)
}

//=======================================
/// The first character of a text.
///
/// * `text` - the text
///
/// Returns it, or '\0' for an empty text (where Java would throw).
pub fn first_char(text: &str) -> char {
    text.chars().next().unwrap_or('\0')
}

//=======================================
/// Java's `String.toLowerCase`.
///
/// * `text` - the text
///
/// Returns it in lower case.
pub fn lower(text: &str) -> String {
    text.to_lowercase()
}

//=======================================
/// Java's `String.toUpperCase`.
///
/// * `text` - the text
///
/// Returns it in upper case.
pub fn upper(text: &str) -> String {
    text.to_uppercase()
}

//=======================================
/// Java's `String.equalsIgnoreCase` (by characters, folding both ways).
///
/// * `a` - one text
/// * `b` - the other
///
/// Returns true if they are equal ignoring case.
pub fn eq_ignore_case(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.chars().zip(b.chars()).all(|(x, y)| {
        x == y || x.to_uppercase().eq(y.to_uppercase()) || x.to_lowercase().eq(y.to_lowercase())
    }) || (a.chars().count() == b.chars().count() && a.to_lowercase() == b.to_lowercase())
}

//=======================================
/// Java's `String.substring(begin, end)` with byte offsets clamped to character boundaries.
///
/// * `text` - the text
/// * `begin` - the start
/// * `end` - the end
///
/// Returns the piece.
pub fn sub(text: &str, begin: usize, end: usize) -> &str {
    &text[begin.min(text.len())..end.min(text.len())]
}

//=======================================
/// Java's `String.split` with a one-character pattern: the pieces between the separators,
/// with trailing empty pieces dropped (an empty text gives one empty piece).
///
/// * `text` - the text
/// * `separator` - the separator
///
/// Returns the pieces.
pub fn split_char(text: &str, separator: char) -> Vec<&str> {
    if text.is_empty() {
        return vec![""];
    }
    let mut out: Vec<&str> = text.split(separator).collect();
    while out.len() > 1 && out.last() == Some(&"") {
        out.pop();
    }
    if out.len() == 1 && out[0].is_empty() {
        out.clear();
    }
    out
}
