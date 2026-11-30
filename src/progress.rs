//! Progress messages and the spinner on standard error, and the verbosity levels (the port
//! of Progress.java). At verbosity 0 only the usual messages are printed, with a spinner
//! during operations that take more than a second (at a terminal; elsewhere one line saying
//! what is being done); 1 adds timings, 2 the commands run, 3 everything exchanged with
//! sigma-rs and the language model.
//!
//! Major items: [`parse_args`], [`log`], [`start`], [`Task`], [`time`]. Used by most modules.

use crate::jre::jfmt;
use std::io::{IsTerminal, Write};
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

static VERBOSITY: AtomicI32 = AtomicI32::new(0);

/// The spinner's shared state: the operation it shows, and the length of its line.
struct Spinner {
    current: Option<Arc<TaskState>>,
    line_length: usize,
}

static LOCK: Mutex<Spinner> = Mutex::new(Spinner { current: None, line_length: 0 });

/// What a running operation shares with its spinner.
struct TaskState {
    label: String,
    start: Instant,
    done: AtomicBool,
    detail: Mutex<Option<String>>,
}

//=======================================
/// Decide whether standard error is a terminal that can show a spinner.
///
/// Returns true if it is.
fn terminal() -> bool {
    std::io::stderr().is_terminal() && std::env::var("TERM").map_or(true, |t| t != "dumb") && std::env::var("NL2KIF_NO_SPINNER").is_err()
}

//=======================================
/// The verbosity.
///
/// Returns 0 to 3.
pub fn verbosity() -> i32 {
    VERBOSITY.load(Ordering::Relaxed)
}

//=======================================
/// Set the verbosity. Side effect: changes it for the whole program.
///
/// * `value` - the level (clamped to 0..3)
pub fn set_verbosity(value: i32) {
    VERBOSITY.store(value.clamp(0, 3), Ordering::Relaxed);
}

//=======================================
/// Take the verbosity options out of a command line: -v, -vv, -vvv, -v N, --verbosity N,
/// --verbosity=N, --verbose. The value of --sigma-arg is left alone. Side effect: sets the
/// verbosity.
///
/// * `args` - the command line
///
/// Returns the other arguments.
pub fn parse_args(args: &[String]) -> Vec<String> {
    let mut rest = Vec::new();
    let mut index = 0;
    let digit = |text: &str| text.len() == 1 && text.as_bytes()[0].is_ascii_digit();
    while index < args.len() {
        let arg = &args[index];
        if arg == "--sigma-arg" && index + 1 < args.len() {
            rest.push(arg.clone());
            rest.push(args[index + 1].clone());
            index += 2;
            continue;
        }
        if arg == "--verbosity" || (arg == "--verbose" && index + 1 < args.len() && digit(&args[index + 1])) {
            index += 1;
            set_verbosity(args.get(index).and_then(|v| v.parse().ok()).unwrap_or(0));
        } else if let Some(value) = arg.strip_prefix("--verbosity=") {
            set_verbosity(value.parse().unwrap_or(0));
        } else if arg == "-v" && index + 1 < args.len() && matches!(args[index + 1].as_str(), "0" | "1" | "2" | "3") {
            index += 1;
            set_verbosity(args[index].parse().unwrap());
        } else if matches!(arg.as_str(), "-v" | "-vv" | "-vvv") {
            set_verbosity(arg.len() as i32 - 1);
        } else if arg == "--verbose" {
            set_verbosity(1);
        } else {
            rest.push(arg.clone());
        }
        index += 1;
    }
    rest
}

//=======================================
/// Print a message on standard error if the verbosity is at least its level (indented
/// above level 0), clearing the spinner first. Side effect: writes to standard error.
///
/// * `level` - the message's level
/// * `message` - the message
pub fn log(level: i32, message: &str) {
    if verbosity() < level {
        return;
    }
    let mut spinner = LOCK.lock().unwrap();
    clear_spinner(&mut spinner);
    let mut err = std::io::stderr().lock();
    let _ = if level == 0 { writeln!(err, "{}", message) } else { writeln!(err, "  {}", message) };
    let _ = err.flush();
}

//=======================================
/// Print a line on standard output, clearing the spinner first. Side effect: writes.
///
/// * `text` - the line
pub fn println(text: &str) {
    let mut spinner = LOCK.lock().unwrap();
    clear_spinner(&mut spinner);
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{}", text);
    let _ = out.flush();
}

//=======================================
/// Run an operation under the spinner.
///
/// * `label` - what is being done
/// * `work` - the operation
///
/// Returns the operation's result.
pub fn run<T>(label: &str, work: impl FnOnce() -> T) -> T {
    let _task = start(label);
    work()
}

/// A running operation: the spinner shows it until it is dropped.
pub struct Task {
    state: Arc<TaskState>,
    background: bool,
    parent: Option<Arc<TaskState>>,
    spinning: bool,
}

//=======================================
/// Start an operation: the outermost one gets the spinner, a nested one shows beside it.
/// Work on a thread other than the main one is background work, with no spinner. Side
/// effects: may start the spinner's thread; at verbosity 2 logs the label.
///
/// * `label` - what is being done
///
/// Returns the task; dropping it ends the operation.
pub fn start(label: &str) -> Task {
    let state = Arc::new(TaskState { label: label.to_string(), start: Instant::now(), done: AtomicBool::new(false), detail: Mutex::new(None) });
    let main_thread = std::thread::current().name() == Some("main");
    if !main_thread {
        if verbosity() >= 2 {
            log(2, &format!("> (background) {}", label));
        }
        return Task { state, background: true, parent: None, spinning: false };
    }
    let mut task = Task { state: state.clone(), background: false, parent: None, spinning: false };
    {
        let mut spinner = LOCK.lock().unwrap();
        match &spinner.current {
            None => {
                spinner.current = Some(state.clone());
                task.spinning = true;
                let shown = state.clone();
                std::thread::Builder::new().name("nl2kif-spinner".into()).spawn(move || spin(shown)).ok();
            }
            Some(outer) => {
                *outer.detail.lock().unwrap() = Some(label.to_string());
                task.parent = Some(outer.clone());
            }
        }
    }
    if verbosity() >= 2 {
        log(2, &format!("> {}", label));
    }
    task
}

impl Task {
    //=======================================
    /// Show a detail beside the label. Side effect: changes the spinner's line.
    ///
    /// * `detail` - the detail
    pub fn update(&self, detail: &str) {
        *self.state.detail.lock().unwrap() = Some(detail.to_string());
    }

    //=======================================
    /// The time since the operation started.
    ///
    /// Returns it, in seconds.
    pub fn seconds(&self) -> f64 {
        self.state.start.elapsed().as_secs_f64()
    }
}

impl Drop for Task {
    //=======================================
    /// End the operation: stop its spinner, and at verbosity 1 log its time.
    fn drop(&mut self) {
        self.state.done.store(true, Ordering::Relaxed);
        {
            let mut spinner = LOCK.lock().unwrap();
            let is_current = spinner.current.as_ref().map_or(false, |c| Arc::ptr_eq(c, &self.state));
            if is_current {
                clear_spinner(&mut spinner);
                spinner.current = None;
            } else if let Some(parent) = &self.parent {
                let mut detail = parent.detail.lock().unwrap();
                if detail.as_deref() == Some(self.state.label.as_str()) {
                    *detail = None;
                }
            }
        }
        let _ = self.spinning;
        if verbosity() >= 1 && !(self.background && verbosity() < 2) {
            log(1, &format!("{}{}: {}", if self.background { "(background) " } else { "" }, self.state.label, time(self.seconds())));
        }
    }
}

//=======================================
/// The spinner's loop: after a second, redraw the line every 150 ms at a terminal, or say
/// once what is being done elsewhere. Side effect: writes to standard error.
///
/// * `task` - the operation shown
fn spin(task: Arc<TaskState>) {
    let frames = ['|', '/', '-', '\\'];
    let mut frame = 0;
    let mut announced = false;
    let tty = terminal();
    std::thread::sleep(Duration::from_millis(1000));
    while !task.done.load(Ordering::Relaxed) {
        {
            let mut spinner = LOCK.lock().unwrap();
            if task.done.load(Ordering::Relaxed) {
                break;
            }
            let detail = task.detail.lock().unwrap().clone();
            let suffix = detail.map(|d| format!(" - {}", d)).unwrap_or_default();
            let mut line = format!("  [{}] {}{} ({} s)", frames[frame % 4], task.label, suffix, jfmt::fixed(task.start.elapsed().as_secs_f64(), 0));
            frame += 1;
            let mut err = std::io::stderr().lock();
            if tty {
                if line.chars().count() > 110 {
                    line = line.chars().take(107).collect::<String>() + "...";
                }
                let len = line.chars().count();
                let _ = write!(err, "\r{}{}", line, " ".repeat(spinner.line_length.saturating_sub(len)));
                spinner.line_length = len;
                let _ = err.flush();
            } else if !announced && verbosity() < 2 {
                let _ = writeln!(err, "  {}...", task.label);
                announced = true;
            }
        }
        std::thread::sleep(Duration::from_millis(if tty { 150 } else { 5000 }));
    }
}

//=======================================
/// Clear the spinner's line. Side effect: writes to standard error.
///
/// * `spinner` - the spinner's state
fn clear_spinner(spinner: &mut Spinner) {
    if spinner.line_length > 0 && terminal() {
        let mut err = std::io::stderr().lock();
        let _ = write!(err, "\r{}\r", " ".repeat(spinner.line_length));
        let _ = err.flush();
    }
    spinner.line_length = 0;
}

//=======================================
/// Write a duration as the messages show it: "350 ms", "4.2 s", "1 min 15 s".
///
/// * `value` - the duration in seconds
///
/// Returns the text.
pub fn time(value: f64) -> String {
    if value < 1.0 {
        return format!("{} ms", jfmt::fixed(value * 1000.0, 0));
    }
    if value < 60.0 {
        return format!("{} s", jfmt::fixed(value, 1));
    }
    format!("{} min {:02} s", value as i64 / 60, value as i64 % 60)
}

//=======================================
/// Print the command line interface.
pub fn show_help() {
    println!("Progress class: progress messages and the spinner on standard error");
    println!("  options (with a leading '-'):");
    println!("  h - show this help screen");
    println!("  s <seconds> - run an operation that waits for the given time, under the spinner");
    println!("  t <seconds> - print a duration as the messages show it");
    println!("  l <level> \"<message>\" - print the message if the verbosity (set with -v,");
    println!("      -vv or -vvv before the option) is at least the level");
}

//=======================================
/// Run the command line interface: see [`show_help`].
///
/// * `args` - the option and its arguments
///
/// Returns the exit status.
pub fn main(args: &[String]) -> Result<i32, String> {
    let rest = parse_args(args);
    if rest.len() < 2 || rest[0] == "-h" {
        show_help();
        return Ok(0);
    }
    match rest[0].as_str() {
        "-s" => {
            let seconds: f64 = rest[1].parse().map_err(|_| format!("not a number: {}", rest[1]))?;
            run(&format!("waiting {} s", rest[1]), || std::thread::sleep(Duration::from_secs_f64(seconds)));
            println!("done");
        }
        "-t" => println!("{}", time(rest[1].parse().map_err(|_| format!("not a number: {}", rest[1]))?)),
        "-l" => {
            if rest.len() > 2 {
                log(rest[1].parse().map_err(|_| format!("not a number: {}", rest[1]))?, &rest[2]);
            } else {
                show_help();
            }
        }
        _ => show_help(),
    }
    Ok(0)
}
