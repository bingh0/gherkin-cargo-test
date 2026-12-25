//! The platform probe. It asks this system the questions whose answers the
//! runner's code assumes, prints one table row for each answer, and always
//! ends with code 0: a question that cannot be asked here says why, and one
//! that panics or hangs says that. How to read it: tools/probe/README.md.
//!
//! The same binary is also every child process the questions need: `--as
//! <role>` (src/roles.rs).

mod files;
mod paths;
mod processes;
mod roles;
mod system;

use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// A question group that says nothing for this long is given up.
const SILENCE: Duration = Duration::from_secs(60);

type Questions = fn(&Ask);

struct Row {
    id: String,
    question: String,
    answer: String,
    kind: String,
    code: String,
}

/// Where a group of questions puts its answers, and its own scratch folder.
pub struct Ask {
    group: &'static str,
    rows: Sender<Row>,
    /// The parts that did not come to their end.
    broken: Arc<AtomicUsize>,
    /// As the system gives the temporary folder: not resolved.
    pub scratch: PathBuf,
}

impl Ask {
    /// Ask some questions of the group. When the staging of one breaks, a row
    /// says so and the next part is asked all the same.
    pub fn part(&self, questions: impl FnOnce(&Ask)) {
        let asked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| questions(self)));
        if let Err(panic) = asked {
            self.broken.fetch_add(1, Ordering::Relaxed);
            let why = panic
                .downcast_ref::<String>()
                .map(String::as_str)
                .or_else(|| panic.downcast_ref::<&str>().copied())
                .unwrap_or("a panic with no text");
            self.say(
                "TROUBLE",
                "did the questions here get their answers",
                format!("NO: the staging after the row above broke: {why}"),
            );
        }
    }

    /// An answer that is no error.
    pub fn say(&self, id: &str, question: &str, answer: impl Into<String>) {
        self.row(id, question, answer.into(), String::new(), String::new());
    }

    /// What the system answered to one call.
    pub fn told<T>(&self, id: &str, question: &str, result: &io::Result<T>) {
        self.told_as(id, question, result, |_| "ok".to_string());
    }

    pub fn told_as<T>(
        &self,
        id: &str,
        question: &str,
        result: &io::Result<T>,
        ok: impl FnOnce(&T) -> String,
    ) {
        match result {
            Ok(value) => self.say(id, question, ok(value)),
            Err(e) => self.row(
                id,
                question,
                format!("ERROR {e}"),
                format!("{:?}", e.kind()),
                e.raw_os_error().map_or(String::new(), |c| c.to_string()),
            ),
        }
    }

    /// A question that this system does not have, or that could not be staged.
    pub fn not_asked(&self, id: &str, question: &str, why: &str) {
        self.say(id, question, format!("NOT ASKED: {why}"));
    }

    fn row(&self, id: &str, question: &str, answer: String, kind: String, code: String) {
        let _ = self.rows.send(Row {
            id: format!("{}.{id}", self.group),
            question: question.to_string(),
            answer,
            kind,
            code,
        });
    }

    /// A new, empty folder.
    pub fn folder(&self, name: &str) -> PathBuf {
        let dir = self.scratch.join(self.group).join(name);
        std::fs::create_dir_all(&dir).expect("make a scratch folder");
        dir
    }
}

/// An error as one word for a count: its kind, and the system's code.
pub fn word(e: &io::Error) -> String {
    match e.raw_os_error() {
        Some(code) => format!("{:?}/{code}", e.kind()),
        None => format!("{:?}", e.kind()),
    }
}

fn cell(text: &str) -> String {
    text.replace('|', "\\|")
        .replace('\r', "<CR>")
        .replace('\n', "<LF>")
}

fn print(row: &Row) {
    // A closed output is not the probe's failure either.
    let _ = writeln!(
        io::stdout(),
        "| {} | {} | {} | {} | {} |",
        row.id,
        cell(&row.question),
        cell(&row.answer),
        row.kind,
        row.code
    );
    let _ = io::stdout().flush();
}

/// Ask one group on a thread of its own and print its rows as they come.
/// Returns how many, and whether every part of the group came to its end.
fn ask(group: &'static str, scratch: &Path, questions: Questions) -> (usize, bool) {
    let (rows, answers) = channel();
    let broken = Arc::new(AtomicUsize::new(0));
    let ask = Ask {
        group,
        rows,
        broken: broken.clone(),
        scratch: scratch.to_path_buf(),
    };
    let began = Instant::now();
    std::thread::spawn(move || ask.part(questions));
    let mut count = 0;
    loop {
        match answers.recv_timeout(SILENCE) {
            Ok(row) => {
                count += 1;
                print(&row);
            }
            Err(RecvTimeoutError::Disconnected) => break,
            Err(RecvTimeoutError::Timeout) => {
                print(&Row {
                    id: format!("{group}.TROUBLE"),
                    question: "did every question of this group get its answer".into(),
                    answer: format!(
                        "NO: no answer in {} s after the row above; the group is given up",
                        SILENCE.as_secs()
                    ),
                    kind: String::new(),
                    code: String::new(),
                });
                return (count + 1, false);
            }
        }
    }
    eprintln!(
        "probe: {group}: {count} rows in {} ms",
        began.elapsed().as_millis()
    );
    (count, broken.load(Ordering::Relaxed) == 0)
}

fn main() {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.first().is_some_and(|a| a == "--as") {
        roles::play(&args[1..]);
    }
    let scratch = std::env::temp_dir().join(format!("gct-probe-{}", std::process::id()));
    let made = std::fs::create_dir_all(&scratch);
    println!("| id | question | what happened | kind | code |");
    println!("| --- | --- | --- | --- | --- |");
    if let Err(e) = &made {
        println!(
            "| probe.scratch | can the probe make its folder | ERROR {e} | {:?} | |",
            e.kind()
        );
    }
    let groups: [(&'static str, Questions); 5] = [
        ("system", system::system),
        ("checkout", system::checkout),
        ("path", paths::paths),
        ("file", files::files),
        ("process", processes::processes),
    ];
    let mut total = 0;
    let mut whole = 0;
    for (group, questions) in groups {
        let (count, ended) = ask(group, &scratch, questions);
        total += count;
        whole += usize::from(ended);
    }
    println!();
    // The last line: a table without it was cut short.
    println!(
        "probe: {total} rows; {whole} of {} groups came to their end",
        groups.len()
    );
    let _ = std::fs::remove_dir_all(&scratch);
    // A group that was given up may still hold threads.
    std::process::exit(0);
}
