//! Word lists and helpers for recognizing proper names that SUMO and WordNet don't know:
//! titles, company suffixes, place words, connectives ("Bank of Ireland"), and given names
//! missing from the first-name list (the port of NamedEntities.java). Used by the parser.

use crate::jre::fxhash::HashSet;
use std::sync::LazyLock;

//=======================================
/// Make a set of words.
///
/// * `words` - the words
///
/// Returns the set.
fn set(words: &[&'static str]) -> HashSet<&'static str> {
    words.iter().copied().collect()
}

/// Courtesy titles: "Mr. Smith".
pub static COURTESY_TITLES: LazyLock<HashSet<&'static str>> =
    LazyLock::new(|| set(&["mr", "mrs", "ms", "miss", "dr", "prof", "sir", "dame", "mx"]));
/// Titles of offices: "President Lincoln".
pub static OFFICE_TITLES: LazyLock<HashSet<&'static str>> = LazyLock::new(|| set(&["president", "senator", "governor", "king", "queen", "prince",
    "princess", "general", "captain", "professor", "judge", "justice", "mayor", "minister", "chancellor",
    "sheikh", "pope", "bishop", "rabbi", "imam", "lord", "lady", "colonel", "sergeant", "lieutenant",
    "admiral", "commissioner", "ambassador", "chairman", "chairwoman", "detective", "officer", "father",
    "sister", "brother", "saint", "st", "uncle", "aunt", "coach"]));
/// The last words of company names: "Acme Inc.".
pub static COMPANY_SUFFIXES: LazyLock<HashSet<&'static str>> = LazyLock::new(|| set(&["inc", "incorporated", "corp", "corporation", "ltd",
    "limited", "llc", "plc", "co", "company", "gmbh", "ag", "sa", "llp", "group", "holdings"]));
/// The first words of place names: "Lake Tahoe".
pub static PLACE_PREFIXES: LazyLock<HashSet<&'static str>> = LazyLock::new(|| set(&["lake", "mount", "mt", "fort", "cape", "port", "gulf", "bay",
    "isle", "island", "river", "camp", "point", "glacier", "loch", "mountains", "sea"]));
/// Lower-case words inside names: "Bank of Ireland".
pub static CONNECTIVES: LazyLock<HashSet<&'static str>> = LazyLock::new(|| set(&["of", "the", "de", "del", "la", "le", "van", "von", "der", "den",
    "da", "di", "du", "al", "bin", "ibn", "and", "&", "y"]));
/// Given names missing from the first-name list.
pub static EXTRA_GIVEN_NAMES: LazyLock<HashSet<&'static str>> = LazyLock::new(|| set(&["narendra", "xi", "vladimir", "emmanuel", "olaf", "angela",
    "jacinda", "recep", "shinzo", "fumio", "luiz", "inacio", "cyril", "volodymyr", "giorgia", "pedro", "justin",
    "rishi", "keir", "mohammed", "muhammad", "ahmed", "ali", "fatima", "hassan", "hussein", "omar", "yusuf",
    "wei", "li", "ming", "hiroshi", "yuki", "akira", "kenji", "sanjay", "rahul", "priya", "amit", "sunil",
    "raj", "arjun", "deepak", "anil", "vijay", "lakshmi", "chen", "jin", "seo", "min", "joon", "olu", "chinedu",
    "kwame", "kofi", "ama", "nelson", "thabo", "jacob", "boris", "sergei", "dmitri", "ivan", "igor", "olga",
    "natasha", "pierre", "jacques", "francois", "jean", "giuseppe", "giovanni", "matteo", "lorenzo", "sven",
    "lars", "bjorn", "ingrid", "hans", "jurgen", "klaus", "wolfgang", "helmut", "gerhard", "javier", "jose",
    "carlos", "luis", "miguel", "juan", "alejandro", "diego", "lula", "andres", "manuel", "benjamin", "yair",
    "naftali", "abdel", "fattah", "bashar", "kim", "moon", "yoon", "shehbaz", "imran", "nawaz", "benazir"]));

//=======================================
/// Decide whether a token is capitalized like part of a name: it starts with an upper-case
/// letter.
///
/// * `token` - the token
///
/// Returns true if it does.
pub fn capitalized(token: &str) -> bool {
    token.chars().next().map_or(false, |c| c.is_uppercase() && crate::jre::jstr::is_letter(c))
}

//=======================================
/// A lower-case word without a final full stop ("inc." gives "inc").
///
/// * `low` - the word
///
/// Returns it without the full stop.
pub fn bare(low: &str) -> &str {
    low.strip_suffix('.').unwrap_or(low)
}

//=======================================
/// The initials of a name, for naming its variable ("Roaring Creek" gives "RC").
///
/// * `name` - the name
///
/// Returns the initials, or "N" if no word is capitalized.
pub fn initials(name: &str) -> String {
    let out: String = crate::jre::regex::split(name, r"\s+")
        .iter()
        .filter_map(|word| word.chars().next().filter(|c| c.is_uppercase()))
        .collect();
    if out.is_empty() { "N".to_string() } else { out }
}

//=======================================
/// Print the command line interface.
pub fn show_help() {
    println!("NamedEntities class: word lists and helpers for guessing the type of a proper name");
    println!("  options (with a leading '-'):");
    println!("  h - show this help screen");
    println!("  w <word> - say which of the name word lists the word is in");
    println!("  i \"<name>\" - print the initials used to make a variable for the name");
    println!("  c <word> - say whether the word is capitalized like part of a name");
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
        "-w" => {
            let lower = text.to_lowercase();
            let word = bare(&lower);
            let lists: [(&str, &HashSet<&str>); 6] = [
                ("courtesy title", &COURTESY_TITLES), ("office title", &OFFICE_TITLES), ("company suffix", &COMPANY_SUFFIXES),
                ("place prefix", &PLACE_PREFIXES), ("connective", &CONNECTIVES), ("extra given name", &EXTRA_GIVEN_NAMES)];
            let mut found = false;
            for (name, list) in lists {
                if list.contains(word) {
                    println!("{}: {}", word, name);
                    found = true;
                }
            }
            if !found {
                println!("{}: in none of the lists", word);
            }
        }
        "-i" => println!("{}", initials(&text)),
        "-c" => println!("{}{} capitalized like a name", text, if capitalized(&text) { " is" } else { " is not" }),
        _ => show_help(),
    }
    Ok(0)
}
