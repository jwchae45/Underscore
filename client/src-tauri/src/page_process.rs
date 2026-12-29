//! Watches the process that WebKitGTK draws the window with.

use std::cell::{Cell, RefCell};
use std::fs::{read_to_string, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use gtk::glib::{self, ControlFlow, Propagation};
use gtk::prelude::WidgetExt;
use webkit2gtk::{WebView, WebViewExt};

/// How often the memory is read, which nobody can ask of a process that is gone.
const EVERY: Duration = Duration::from_secs(2);

/// Without this the window keeps its last picture and answers nothing once that process is gone.
/// What happened is written to `log`.
pub fn watch(view: &WebView, log: PathBuf) {
    let last = Rc::new(RefCell::new(memory()));
    let reading = last.clone();
    glib::timeout_add_local(EVERY, move || {
        *reading.borrow_mut() = memory();
        ControlFlow::Continue
    });

    // A page that dies by itself each time it is loaded would be loaded for ever.
    let is_used = Rc::new(Cell::new(true));
    let used = is_used.clone();
    view.connect_button_press_event(move |_, _| {
        used.set(true);
        Propagation::Proceed
    });
    let used = is_used.clone();
    view.connect_key_press_event(move |_, _| {
        used.set(true);
        Propagation::Proceed
    });
    let used = is_used.clone();
    view.connect_scroll_event(move |_, _| {
        used.set(true);
        Propagation::Proceed
    });

    let to = log.clone();
    view.connect_web_process_terminated(move |view, reason| {
        let is_loaded = is_used.replace(false);
        let then = if is_loaded {
            "loaded again"
        } else {
            "not loaded again"
        };
        let (before, now) = (last.borrow(), memory());
        write(
            &to,
            &format!("gone, {reason:?}, {then}; before: {before}; now: {now}"),
        );
        if is_loaded {
            view.reload();
        }
    });
    view.connect_is_web_process_responsive_notify(move |view| {
        let what = if view.is_web_process_responsive() {
            "answers again"
        } else {
            "does not answer"
        };
        write(&log, &format!("{what}; {}", memory()));
    });
}

fn write(log: &Path, what: &str) {
    let now = glib::DateTime::now_local().and_then(|now| now.format_iso8601());
    let now = now.map(String::from).unwrap_or_default();
    // Nothing else can be told when the disk refuses it.
    let _ = log.parent().map(std::fs::create_dir_all);
    let file = OpenOptions::new().create(true).append(true).open(log);
    let _ = file.and_then(|mut file| writeln!(file, "{now} {what}"));
}

/// The state and the memory of the process, and what the computer has left.
fn memory() -> String {
    let main = std::process::id();
    let children = read_to_string(format!("/proc/self/task/{main}/children")).unwrap_or_default();
    let mut said: Vec<String> = children
        .split_whitespace()
        .filter_map(|id| {
            let status = read_to_string(format!("/proc/{id}/status")).ok()?;
            // The kernel cuts names after 15 letters.
            (field(&status, "Name:")? == "WebKitWebProces").then(|| {
                let at = read_to_string(format!("/proc/{id}/wchan")).unwrap_or_default();
                let [state, held, swapped] =
                    ["State:", "VmRSS:", "VmSwap:"].map(|key| field(&status, key).unwrap_or("?"));
                format!("process {id} state {state} in {at}, memory {held}, swapped {swapped}")
            })
        })
        .collect();
    let of_all = read_to_string("/proc/meminfo").unwrap_or_default();
    let killed = read_to_string("/proc/vmstat").unwrap_or_default();
    said.push(format!(
        "computer free {}, swap free {}, killed for memory {}",
        field(&of_all, "MemAvailable:").unwrap_or("?"),
        field(&of_all, "SwapFree:").unwrap_or("?"),
        field(&killed, "oom_kill ").unwrap_or("?"),
    ));
    said.join(", ")
}

fn field<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    text.lines()
        .find_map(|line| line.strip_prefix(key))
        .map(str::trim)
}
