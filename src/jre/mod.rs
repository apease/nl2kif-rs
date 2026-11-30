//! Support for the port from Java: java.util.regex's matching rules ([`regex`]), the
//! iteration order of java.util.HashMap and HashSet ([`jmap`]), Java's formatting of numbers
//! ([`jfmt`]), and the String methods whose rules differ from Rust's ([`jstr`]).

pub mod fxhash;
pub mod jfmt;
pub mod jmap;
pub mod jstr;
pub mod regex;
pub mod time;
