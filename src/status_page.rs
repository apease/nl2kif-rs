//! The HTML page of test results (the port of StatusPage.java): summary cards, a bar of the
//! tests by status, a table by category, filters, and each test's outcome with its reason,
//! translations and readings.
//!
//! Major items: [`html`], [`ms`], [`esc`]. Used by the status command.

use crate::jre::jfmt;
use crate::jre::time::LocalDateTime;
use crate::test_status::{Outcome, Status, STATUSES};
use std::path::{Path, PathBuf};

//=======================================
/// The page.
///
/// * `outcomes` - the tests' outcomes
/// * `grammar` - the grammar's file
/// * `sheet` - the ProcessTypes sheet's file, or "none"
/// * `files` - the test files
/// * `load_ms` - the time to load the grammar
/// * `run_ms` - the time to run the tests
///
/// Returns the HTML.
pub fn html(outcomes: &[Outcome], grammar: &Path, sheet: &str, files: &[PathBuf], load_ms: f64, run_ms: f64) -> String {
    let counts = count_by_status(outcomes);
    let max_time = outcomes.iter().map(|o| o.millis).fold(None, |acc: Option<f64>, m| Some(acc.map_or(m, |a| a.max(m)))).unwrap_or(1.0);
    let mut builder = String::with_capacity(64 * 1024 + outcomes.len() * 1500);
    builder.push_str("<!DOCTYPE html>\n<html lang=\"en\"><head><meta charset=\"utf-8\">\n");
    builder.push_str("<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n");
    builder.push_str("<title>NL2KIF test performance status</title>\n<style>");
    builder.push_str(CSS);
    builder.push_str("</style></head><body>\n");
    header(&mut builder, outcomes, grammar, sheet, files);
    cards(&mut builder, outcomes, &counts, max_time, load_ms, run_ms);
    status_bar(&mut builder, &counts);
    category_table(&mut builder, outcomes);
    filters(&mut builder, outcomes, &counts);
    for (index, outcome) in outcomes.iter().enumerate() {
        result(&mut builder, outcome, index, max_time);
    }
    builder.push_str("</div></section></main>\n<script>");
    builder.push_str(JS);
    builder.push_str("</script></body></html>\n");
    builder
}

//=======================================
/// The number of tests of each status.
///
/// * `outcomes` - the outcomes
///
/// Returns the counts, by the statuses' order.
fn count_by_status(outcomes: &[Outcome]) -> Vec<(Status, usize)> {
    STATUSES.iter().map(|&status| (status, outcomes.iter().filter(|o| o.status == status).count())).collect()
}

//=======================================
/// The count of a status.
///
/// * `counts` - the counts
/// * `status` - the status
///
/// Returns the count.
fn count(counts: &[(Status, usize)], status: Status) -> usize {
    counts.iter().find(|(s, _)| *s == status).map_or(0, |(_, c)| *c)
}

//=======================================
/// The month's English name.
///
/// * `month` - 1 to 12
///
/// Returns the name.
fn month_name(month: u32) -> &'static str {
    crate::parser::MONTHS.get(month as usize - 1).copied().unwrap_or("")
}

//=======================================
/// The page's header: the date, the grammar, the sheet and the test files.
fn header(builder: &mut String, outcomes: &[Outcome], grammar: &Path, sheet: &str, files: &[PathBuf]) {
    let now = LocalDateTime::now();
    let date = format!("{} {} {}, {:02}:{:02}", now.day, month_name(now.month), now.year, now.hour, now.minute);
    let file_name = |path: &Path| path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| path.to_string_lossy().to_string());
    builder.push_str("<header><div class=\"wrap\"><h1>NL2KIF test performance status</h1><p class=\"meta\">");
    builder.push_str(&esc(&date));
    builder.push_str(&format!(" &middot; grammar <code>{}</code>", esc(&file_name(grammar))));
    builder.push_str(&format!(" &middot; ProcessTypes <code>{}</code>", esc(&file_name(Path::new(sheet)))));
    builder.push_str(" &middot; tests from ");
    let mut sources: Vec<String> = files.iter().map(|path| format!("<code>{}</code>", esc(&path.to_string_lossy()))).collect();
    if outcomes.iter().any(|o| o.test.file == "selftest") {
        sources.push("template round trips".to_string());
    }
    builder.push_str(&sources.join(", "));
    builder.push_str("</p></div></header>\n<main class=\"wrap\">\n");
}

//=======================================
/// The summary cards: pass rate, tests, not passing, times.
fn cards(builder: &mut String, outcomes: &[Outcome], counts: &[(Status, usize)], max_time: f64, load_ms: f64, run_ms: f64) {
    let total = outcomes.len();
    let unchecked = count(counts, Status::Unchecked);
    let checked = total - unchecked;
    let passed = count(counts, Status::Pass);
    let mut times: Vec<f64> = outcomes.iter().filter(|o| o.status != Status::Timeout).map(|o| o.millis).collect();
    times.sort_by(f64::total_cmp);
    builder.push_str("<section class=\"cards\">");
    card(builder, &if checked == 0 { "&ndash;".to_string() } else { pct(passed, checked) }, "pass rate", &format!("{} of {} checked tests translate (and answer) correctly", passed, checked));
    card(builder, &total.to_string(), "tests", &format!("{} categories{}", categories(outcomes).len(), if unchecked > 0 { format!(", {} unchecked", unchecked) } else { String::new() }));
    let failing = checked - passed;
    let ranked = count(counts, Status::Ranked);
    card(builder, &failing.to_string(), "not passing", &format!("{} ranked lower, {} wrong or missing", ranked, failing as i64 - ranked as i64));
    card(builder, &ms(median(&times)), "median time per sentence", &format!("95th percentile {}, slowest {}", ms(percentile(&times, 0.95)), ms(max_time)));
    card(builder, &ms(run_ms), "total translation time", &format!("plus {} to load the grammar", ms(load_ms)));
    builder.push_str("</section>\n");
}

//=======================================
/// The bar of the tests by status, and its legend.
fn status_bar(builder: &mut String, counts: &[(Status, usize)]) {
    builder.push_str("<section><div class=\"bar\" role=\"img\" aria-label=\"tests by status\">");
    for &(status, n) in counts {
        if n == 0 {
            continue;
        }
        builder.push_str(&format!("<span class=\"seg {}\" style=\"flex:{}\" title=\"{}: {}\"></span>", status.css(), n, esc(status.label()), n));
    }
    builder.push_str("</div><div class=\"legend\">");
    for &(status, n) in counts {
        if n == 0 {
            continue;
        }
        builder.push_str(&format!("<span><i class=\"dot {}\"></i>{} <b>{}</b></span>", status.css(), esc(status.label()), n));
    }
    builder.push_str("</div></section>\n");
}

//=======================================
/// The table of the tests by category.
fn category_table(builder: &mut String, outcomes: &[Outcome]) {
    builder.push_str("<section><h2>By category</h2><div class=\"scroll\"><table class=\"cats\"><thead><tr>");
    builder.push_str("<th>Category</th><th class=\"num\">Tests</th><th class=\"num\">Pass</th>");
    builder.push_str("<th class=\"num\">Ranked lower</th><th class=\"num\">Wrong / none</th><th class=\"num\">Unchecked</th>");
    builder.push_str("<th>Pass rate</th><th class=\"num\">Median time</th><th class=\"num\">Slowest</th></tr></thead><tbody>");
    for (category, group) in categories(outcomes) {
        category_row(builder, &category, &group);
    }
    builder.push_str("</tbody></table></div></section>\n");
}

//=======================================
/// A category's row.
fn category_row(builder: &mut String, category: &str, group: &[&Outcome]) {
    let (mut passed, mut ranked, mut failed, mut unchecked) = (0, 0, 0, 0);
    for outcome in group {
        match outcome.status {
            Status::Pass => passed += 1,
            Status::Ranked => ranked += 1,
            Status::Unchecked => unchecked += 1,
            _ => failed += 1,
        }
    }
    let checked = group.len() - unchecked;
    let mut times: Vec<f64> = group.iter().map(|o| o.millis).collect();
    times.sort_by(f64::total_cmp);
    builder.push_str(&format!(
        "<tr><td><a href=\"#\" data-cat-link=\"{}\">{}</a></td><td class=\"num\">{}</td><td class=\"num\">{}</td><td class=\"num\">{}</td><td class=\"num\">{}</td><td class=\"num\">{}</td><td><div class=\"mini\"><span style=\"width:{}%\"></span></div> {}</td><td class=\"num\">{}</td><td class=\"num\">{}</td></tr>",
        esc(category),
        esc(category),
        group.len(),
        passed,
        zero(ranked),
        zero(failed),
        zero(unchecked),
        if checked == 0 { 0 } else { (100.0 * passed as f64 / checked as f64 + 0.5).floor() as i64 },
        if checked == 0 { "&ndash;".to_string() } else { pct(passed, checked) },
        ms(median(&times)),
        ms(times.last().copied().unwrap_or(0.0))
    ));
}

//=======================================
/// The filters: status chips, category, search and sort.
fn filters(builder: &mut String, outcomes: &[Outcome], counts: &[(Status, usize)]) {
    let total = outcomes.len();
    let failing = total - count(counts, Status::Unchecked) - count(counts, Status::Pass);
    builder.push_str("<section><h2>Results</h2><div class=\"tools\"><div class=\"chips\" id=\"status-filter\">");
    builder.push_str(&format!("<button class=\"chip on\" data-status=\"all\">All <b>{}</b></button>", total));
    builder.push_str(&format!("<button class=\"chip\" data-status=\"notpass\">Not passing <b>{}</b></button>", failing));
    for &(status, n) in counts {
        if n == 0 {
            continue;
        }
        builder.push_str(&format!("<button class=\"chip\" data-status=\"{}\"><i class=\"dot {}\"></i>{} <b>{}</b></button>", status.name(), status.css(), esc(status.label()), n));
    }
    builder.push_str("</div><div class=\"row\"><select id=\"cat\" aria-label=\"category\"><option value=\"\">All categories</option>");
    for (category, _) in categories(outcomes) {
        builder.push_str(&format!("<option>{}</option>", esc(&category)));
    }
    builder.push_str("</select><input id=\"q\" type=\"search\" placeholder=\"Search sentences, translations, reasons\" aria-label=\"search\">");
    builder.push_str("<select id=\"sort\" aria-label=\"sort\"><option value=\"order\">Test order</option>");
    builder.push_str("<option value=\"slow\">Slowest first</option></select>");
    builder.push_str("<button class=\"plain\" id=\"expand\">Expand shown</button></div>");
    builder.push_str("<p class=\"count\" id=\"count\"></p></div>\n<div id=\"list\">");
}

//=======================================
/// A test's outcome.
fn result(builder: &mut String, outcome: &Outcome, index: usize, max_time: f64) {
    let test = &outcome.test;
    let top = outcome.readings.first().map(|r| r.kif.clone());
    let search = crate::jre::jstr::lower(&format!(
        "{} {} {} {} {} {}",
        test.facts.join(" "),
        test.sentence,
        top.clone().unwrap_or_default(),
        outcome.reason,
        test.note.clone().unwrap_or_default(),
        outcome.answer.clone().unwrap_or_default()
    ));
    builder.push_str(&format!(
        "<details class=\"res\" data-i=\"{}\" data-status=\"{}\" data-cat=\"{}\" data-time=\"{}\" data-text=\"{}\"><summary>",
        index,
        outcome.status.name(),
        esc(&test.category),
        jfmt::fixed(outcome.millis, 3),
        esc(&search)
    ));
    builder.push_str(&format!("<span class=\"tag {}\">{}</span>", outcome.status.css(), esc(outcome.status.label())));
    builder.push_str("<span class=\"sent\">");
    if !(test.facts.is_empty() && test.discourse.is_empty()) {
        let earlier = if test.discourse.is_empty() { &test.facts } else { &test.discourse };
        builder.push_str(&format!("<span class=\"muted\">{} </span>", esc(&earlier.join(" "))));
    }
    builder.push_str(&esc(&test.sentence));
    builder.push_str(&format!("<small>{}{}</small></span>", esc(&test.category), test.note.as_ref().map_or(String::new(), |n| format!(" &middot; {}", esc(n)))));
    let width = ((100.0 * outcome.millis / max_time + 0.5).floor() as i64).max(1);
    builder.push_str(&format!("<span class=\"time\"><span class=\"tbar\"><span style=\"width:{}%\"></span></span>{}</span></summary><div class=\"body\">", width, ms(outcome.millis)));
    if !crate::jre::jstr::is_blank(&outcome.reason) {
        builder.push_str(&format!("<p class=\"reason {}\">{}</p>", outcome.status.css(), esc(&outcome.reason)));
    }
    statements(builder, outcome);
    if !test.answers.is_empty() || outcome.answer.is_some() {
        builder.push_str(&format!(
            "<h4>Answer</h4><p>expected <b>{}</b> &middot; the prover's answer <b>{}</b></p>",
            esc(&if test.answers.is_empty() { "(none given)".to_string() } else { test.answers.join(" or ") }),
            outcome.answer.as_ref().map_or("not asked".to_string(), |a| esc(a))
        ));
    }
    translations(builder, outcome);
    builder.push_str(&format!(
        "<p class=\"muted src\">{}{}{}</p></div></details>\n",
        esc(&test.file),
        if test.line > 0 { format!(":{}", test.line) } else { String::new() },
        if crate::jre::jstr::is_blank(&test.options) { String::new() } else { format!(" &middot; options <code>{}</code>", esc(&test.options)) }
    ));
}

//=======================================
/// The statements (or the discourse) of a test, with their translations.
fn statements(builder: &mut String, outcome: &Outcome) {
    let test = &outcome.test;
    let (title, list) = if !test.discourse.is_empty() {
        ("Discourse so far", &test.discourse)
    } else if !test.facts.is_empty() {
        ("Statements", &test.facts)
    } else {
        return;
    };
    builder.push_str(&format!("<h4>{}</h4><ol class=\"facts\">", title));
    for (pos, sentence) in list.iter().enumerate() {
        builder.push_str(&format!("<li>{}", esc(sentence)));
        if let Some((_, kif)) = outcome.facts.get(pos) {
            builder.push_str(&format!("<pre>{}</pre>", esc(kif)));
        }
        builder.push_str("</li>");
    }
    builder.push_str("</ol>");
}

//=======================================
/// The expected translations, the translation, other readings and rejections.
fn translations(builder: &mut String, outcome: &Outcome) {
    let test = &outcome.test;
    let readings = &outcome.readings;
    if !test.expected.is_empty() {
        builder.push_str(&format!("<h4>Expected{}</h4>", if test.question() { " conjecture" } else { "" }));
        for expr in &test.expected {
            builder.push_str(&format!("<pre>{}</pre>", esc(expr)));
        }
    }
    builder.push_str(&format!("<h4>{}</h4>", if test.question() { "The question's conjecture" } else { "Translation" }));
    match readings.first() {
        None => builder.push_str("<p class=\"muted\">none</p>"),
        Some(top) => builder.push_str(&format!(
            "<pre>{}</pre><p class=\"muted\">score {}{}</p>",
            esc(&top.kif),
            jfmt::fixed(top.score, 1),
            if top.unknown_terms.is_empty() { String::new() } else { format!(" &middot; new terms: {}", esc(&top.unknown_terms.join(", "))) }
        )),
    }
    if readings.len() > 1 {
        builder.push_str(&format!("<details class=\"inner\"><summary>Other readings ({})</summary><ol start=\"2\">", readings.len() - 1));
        for pos in 1..readings.len() {
            let hit = pos + 1 == outcome.rank;
            builder.push_str(&format!(
                "<li{}><pre>{}</pre><span class=\"muted\">score {}{}</span></li>",
                if hit { " class=\"hit\"" } else { "" },
                esc(&readings[pos].kif),
                jfmt::fixed(readings[pos].score, 1),
                if hit { " &middot; the expected translation" } else { "" }
            ));
        }
        builder.push_str("</ol></details>");
    }
    if !outcome.rejections.is_empty() {
        builder.push_str(&format!("<details class=\"inner\"><summary>ProcessTypes rejections ({})</summary><ul class=\"rej\">", outcome.rejections.len()));
        for rejection in &outcome.rejections {
            builder.push_str(&format!("<li>{}</li>", esc(rejection)));
        }
        builder.push_str("</ul></details>");
    }
}

//=======================================
/// The outcomes by category, in order of first appearance.
///
/// * `outcomes` - the outcomes
///
/// Returns (category, outcomes) pairs.
fn categories(outcomes: &[Outcome]) -> Vec<(String, Vec<&Outcome>)> {
    let mut map: Vec<(String, Vec<&Outcome>)> = Vec::new();
    for outcome in outcomes {
        match map.iter_mut().find(|(category, _)| *category == outcome.test.category) {
            Some(entry) => entry.1.push(outcome),
            None => map.push((outcome.test.category.clone(), vec![outcome])),
        }
    }
    map
}

//=======================================
/// A summary card.
fn card(builder: &mut String, big: &str, label: &str, sub: &str) {
    builder.push_str(&format!("<div class=\"card\"><div class=\"big\">{}</div><div class=\"label\">{}</div><div class=\"sub\">{}</div></div>", big, esc(label), esc(sub)));
}

//=======================================
/// A percentage, rounded.
///
/// * `part` - the part
/// * `whole` - the whole
///
/// Returns "N%".
fn pct(part: usize, whole: usize) -> String {
    format!("{}%", (100.0 * part as f64 / whole as f64 + 0.5).floor() as i64)
}

//=======================================
/// A count, muted when zero.
///
/// * `count` - the count
///
/// Returns the HTML.
fn zero(count: usize) -> String {
    if count == 0 {
        "<span class=\"muted\">0</span>".to_string()
    } else {
        count.to_string()
    }
}

//=======================================
/// A time as the page shows it: "12 s", "1.5 s", "45 ms", "3.2 ms".
///
/// * `millis` - the time in milliseconds
///
/// Returns the text.
pub fn ms(millis: f64) -> String {
    if millis >= 10_000.0 {
        format!("{} s", jfmt::fixed(millis / 1000.0, 0))
    } else if millis >= 1000.0 {
        format!("{} s", jfmt::fixed(millis / 1000.0, 1))
    } else if millis >= 10.0 {
        format!("{} ms", jfmt::fixed(millis, 0))
    } else {
        format!("{} ms", jfmt::fixed(millis, 1))
    }
}

//=======================================
/// The median of sorted times.
///
/// * `sorted` - the times
///
/// Returns the median.
fn median(sorted: &[f64]) -> f64 {
    percentile(sorted, 0.5)
}

//=======================================
/// A percentile of sorted times.
///
/// * `sorted` - the times
/// * `fraction` - the percentile, 0 to 1
///
/// Returns the time.
fn percentile(sorted: &[f64], fraction: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let index = ((fraction * sorted.len() as f64).ceil() as i64 - 1).max(0) as usize;
    sorted[index.min(sorted.len() - 1)]
}

//=======================================
/// Escape text for HTML.
///
/// * `text` - the text
///
/// Returns it escaped.
pub fn esc(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

//=======================================
/// Print the options.
pub fn show_help() {
    println!("StatusPage class: write the HTML page of test results");
    println!("  options (with a leading '-'):");
    println!("  h - show this help screen");
    println!("  d <out.html> - write a demonstration page with two made-up results");
    println!("  m <milliseconds> - print a time as the page shows it");
    println!("  (the page of real test results is written by the status command: see TestStatus)");
}

//=======================================
/// The command line: a demonstration page, or a time.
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
        "-m" => println!("{}", ms(args[1].parse::<f64>().map_err(|_| format!("For input string: \"{}\"", args[1]))?)),
        "-d" => {
            let outcomes = crate::test_status::demo_outcomes();
            let page = html(&outcomes, Path::new("sumo.grammar"), "data/ProcessTypes.csv", &[PathBuf::from("demo")], 1000.0, 20.0);
            std::fs::write(&args[1], page).map_err(|e| format!("{}: {}", args[1], e))?;
            println!("written to {}", args[1]);
        }
        _ => show_help(),
    }
    Ok(0)
}

pub(crate) const CSS: &str = r#":root{--bg:#f7f7f5;--panel:#fff;--ink:#1d1f21;--muted:#6b6f76;--line:#e3e3df;--accent:#2f5bd3;
  --pass:#1f8a4c;--pass-bg:#e5f4ea;--warn:#a86a00;--warn-bg:#fbf0d9;--fail:#c2352b;--fail-bg:#fbe6e4;
  --error:#7a1f5c;--error-bg:#f4e3ef;--info:#5d6470;--info-bg:#eceef1;
  --mono:ui-monospace,SFMono-Regular,Menlo,Consolas,monospace}
@media (prefers-color-scheme:dark){:root{--bg:#16181b;--panel:#1f2226;--ink:#e7e8ea;--muted:#9aa0a8;--line:#30343a;
  --accent:#7ea2ff;--pass:#5cc98a;--pass-bg:#1c3326;--warn:#e3a94a;--warn-bg:#3a2e17;--fail:#f07a70;--fail-bg:#3d2220;
  --error:#e08ac6;--error-bg:#37202f;--info:#aab1bb;--info-bg:#2a2e34}}
*{box-sizing:border-box}
body{margin:0;background:var(--bg);color:var(--ink);font:15px/1.5 system-ui,-apple-system,"Segoe UI",Roboto,sans-serif}
.wrap{max-width:1180px;margin:0 auto;padding:0 24px}
header{background:var(--panel);border-bottom:1px solid var(--line);padding:28px 0 20px}
h1{margin:0 0 6px;font-size:26px;letter-spacing:-.01em}
h2{font-size:18px;margin:36px 0 12px}
h4{margin:14px 0 4px;font-size:12px;text-transform:uppercase;letter-spacing:.06em;color:var(--muted)}
.meta{margin:0;color:var(--muted);font-size:13.5px}
code{font-family:var(--mono);font-size:.92em}
.cards{display:grid;grid-template-columns:repeat(auto-fit,minmax(190px,1fr));gap:12px;margin-top:24px}
.card{background:var(--panel);border:1px solid var(--line);border-radius:10px;padding:16px 18px}
.big{font-size:30px;font-weight:650;letter-spacing:-.02em;font-variant-numeric:tabular-nums}
.label{font-weight:600;margin-top:2px}.sub{color:var(--muted);font-size:13px;margin-top:4px}
.bar{display:flex;height:14px;border-radius:7px;overflow:hidden;margin-top:24px;gap:2px;background:var(--line)}
.seg.pass{background:var(--pass)}.seg.warn{background:var(--warn)}.seg.fail{background:var(--fail)}
.seg.error{background:var(--error)}.seg.info{background:var(--info)}
.legend{display:flex;flex-wrap:wrap;gap:16px;margin-top:10px;font-size:13.5px;color:var(--muted)}
.legend b{color:var(--ink)}
.dot{display:inline-block;width:9px;height:9px;border-radius:50%;margin-right:6px;vertical-align:baseline}
.dot.pass{background:var(--pass)}.dot.warn{background:var(--warn)}.dot.fail{background:var(--fail)}
.dot.error{background:var(--error)}.dot.info{background:var(--info)}
.scroll{overflow-x:auto;background:var(--panel);border:1px solid var(--line);border-radius:10px}
table{border-collapse:collapse;width:100%;font-size:14px}
th,td{padding:9px 12px;border-bottom:1px solid var(--line);text-align:left;white-space:nowrap}
th{font-size:12px;text-transform:uppercase;letter-spacing:.05em;color:var(--muted);font-weight:600}
tr:last-child td{border-bottom:0}.num{text-align:right;font-variant-numeric:tabular-nums}
td a{color:var(--accent);text-decoration:none}td a:hover{text-decoration:underline}
.mini{display:inline-block;width:80px;height:6px;border-radius:3px;background:var(--fail-bg);vertical-align:middle;overflow:hidden}
.mini span{display:block;height:100%;background:var(--pass)}
.tools{position:sticky;top:0;z-index:2;background:var(--bg);padding:8px 0 4px}
.chips{display:flex;flex-wrap:wrap;gap:6px}
.chip,.plain,select,input{font:inherit;font-size:13.5px;border:1px solid var(--line);background:var(--panel);color:var(--ink);
  border-radius:999px;padding:5px 12px;cursor:pointer}
.chip.on{border-color:var(--accent);box-shadow:inset 0 0 0 1px var(--accent)}
.chip b{font-weight:600;margin-left:2px}
.row{display:flex;flex-wrap:wrap;gap:8px;margin-top:8px}
select,input{border-radius:8px}input{flex:1;min-width:220px;cursor:text}.plain{border-radius:8px}
.count{color:var(--muted);font-size:13px;margin:8px 0 0}
#list{margin-top:6px}
.res{background:var(--panel);border:1px solid var(--line);border-radius:10px;margin:6px 0}
.res>summary{display:grid;grid-template-columns:170px 1fr 130px;gap:14px;align-items:center;padding:10px 14px;
  cursor:pointer;list-style:none}
.res>summary::-webkit-details-marker{display:none}
.res[open]>summary{border-bottom:1px solid var(--line)}
.tag{font-size:12px;font-weight:600;padding:3px 9px;border-radius:999px;justify-self:start;white-space:nowrap}
.tag.pass{color:var(--pass);background:var(--pass-bg)}.tag.warn{color:var(--warn);background:var(--warn-bg)}
.tag.fail{color:var(--fail);background:var(--fail-bg)}.tag.error{color:var(--error);background:var(--error-bg)}
.tag.info{color:var(--info);background:var(--info-bg)}
.sent{min-width:0}.sent small{display:block;color:var(--muted);font-size:12.5px;margin-top:1px}
.time{display:flex;align-items:center;gap:8px;justify-content:flex-end;font-variant-numeric:tabular-nums;font-size:13.5px}
.tbar{width:56px;height:5px;border-radius:3px;background:var(--line);overflow:hidden}
.tbar span{display:block;height:100%;background:var(--accent);opacity:.7}
.body{padding:4px 16px 14px}
.reason{margin:10px 0 4px;padding:9px 12px;border-radius:8px;font-size:14px}
.reason.pass{background:var(--pass-bg)}.reason.warn{background:var(--warn-bg)}.reason.fail{background:var(--fail-bg)}
.reason.error{background:var(--error-bg)}.reason.info{background:var(--info-bg)}
pre{font-family:var(--mono);font-size:12.5px;white-space:pre-wrap;word-break:break-word;margin:4px 0;
  background:var(--bg);border:1px solid var(--line);border-radius:6px;padding:8px 10px}
.muted{color:var(--muted);font-size:12.5px;margin:2px 0}
.inner{margin-top:10px}.inner>summary{cursor:pointer;color:var(--accent);font-size:13.5px}
.inner ol,.inner ul{margin:6px 0;padding-left:22px}.hit pre{border-color:var(--warn)}
.rej li{font-size:13px;margin:4px 0}.src{margin-top:12px}
@media (max-width:700px){.res>summary{grid-template-columns:1fr;gap:6px}.time{justify-content:flex-start}}
"#;

pub(crate) const JS: &str = r#"(function(){
  var list=document.getElementById('list'), items=[].slice.call(list.children);
  var status='all', cat='', q='', sort='order';
  function apply(){
    var shown=0;
    items.forEach(function(el){
      var s=el.dataset.status;
      var ok=(status==='all'||(status==='notpass'?(s!=='PASS'&&s!=='UNCHECKED'):s===status))
        &&(!cat||el.dataset.cat===cat)&&(!q||el.dataset.text.indexOf(q)>=0);
      el.hidden=!ok; if(ok)shown++;
    });
    document.getElementById('count').textContent='Showing '+shown+' of '+items.length+' tests';
  }
  function order(){
    var arr=items.slice();
    if(sort==='slow')arr.sort(function(a,b){return b.dataset.time-a.dataset.time;});
    else arr.sort(function(a,b){return a.dataset.i-b.dataset.i;});
    arr.forEach(function(el){list.appendChild(el);});
  }
  document.getElementById('status-filter').addEventListener('click',function(e){
    var b=e.target.closest('button'); if(!b)return;
    [].forEach.call(this.children,function(c){c.classList.toggle('on',c===b);});
    status=b.dataset.status; apply();
  });
  document.getElementById('cat').addEventListener('change',function(){cat=this.value;apply();});
  document.getElementById('q').addEventListener('input',function(){q=this.value.trim().toLowerCase();apply();});
  document.getElementById('sort').addEventListener('change',function(){sort=this.value;order();});
  document.getElementById('expand').addEventListener('click',function(){
    var open=this.textContent==='Expand shown';
    items.forEach(function(el){if(!el.hidden)el.open=open;});
    this.textContent=open?'Collapse all':'Expand shown';
  });
  [].forEach.call(document.querySelectorAll('[data-cat-link]'),function(a){
    a.addEventListener('click',function(e){e.preventDefault();cat=a.dataset.catLink;
      document.getElementById('cat').value=cat;apply();document.getElementById('q').scrollIntoView({behavior:'smooth'});});
  });
  apply();
})();
"#;
