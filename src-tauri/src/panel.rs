//! FerGit as a panel: shown inside another program's window (the host), on the repository the host
//! names, instead of in a window of its own.
//!
//! The host starts `fergit --panel <window> --repo <path>`, where `<window>` is the number of its
//! native window, and the two talk in lines of text over standard input and output:
//!
//! | Direction | Line | Meaning |
//! |---|---|---|
//! | host to FerGit | `bounds <x> <y> <width> <height>` | Where the panel goes, in pixels of the host's window |
//! | host to FerGit | `focus` | Take the keyboard |
//! | host to FerGit | `hide` | Be out of sight, as the host shows something else there |
//! | host to FerGit | `show` | Be seen again |
//! | FerGit to host | `ready` | The repository is on screen (or why it can't be) |
//! | FerGit to host | `key <chord>` | A key press that is the host's, e.g. `ctrl+shift+g` |
//!
//! Lines rather than window messages, so neither side ever waits on the other: a host stays
//! responsive while FerGit is busy. FerGit exits when its input ends, so it never outlives a host.
//! Unknown lines are ignored, so either side can be the newer one.

use std::ffi::OsString;
#[cfg(windows)]
use std::io::BufRead;
use std::io::Write;
use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};
#[cfg(windows)]
use std::time::Duration;

use tauri::{AppHandle, Manager, State};
#[cfg(windows)]
use tauri::{PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindowBuilder};

/// What the command line asks of a panel.
#[derive(Debug, PartialEq, Eq)]
pub struct PanelArgs {
    /// The host's native window.
    host: isize,
    repository: PathBuf,
}

impl PanelArgs {
    /// `None` unless the arguments ask for a panel completely: FerGit then opens its own window.
    pub fn parse(args: impl IntoIterator<Item = OsString>) -> Option<PanelArgs> {
        let (mut host, mut repository) = (None, None);
        let mut args = args.into_iter();
        while let Some(arg) = args.next() {
            match arg.to_str() {
                Some("--panel") => host = args.next()?.to_str()?.parse().ok(),
                Some("--repo") => repository = args.next().map(PathBuf::from),
                _ => {}
            }
        }
        Some(PanelArgs { host: host?, repository: repository? })
    }
}

/// The panel that FerGit runs as, if it does: only then it has a host to write to.
pub struct Panel {
    is_panel: bool,
    sight: Mutex<Sight>,
}

/// What decides whether the panel is to be seen: it is once the page has something to show, unless
/// the host has it out of sight, which can come first.
#[derive(Clone, Copy, Debug, Default)]
struct Sight {
    ready: bool,
    hidden: bool,
}

impl Sight {
    fn is_visible(self) -> bool {
        self.ready && !self.hidden
    }
}

impl Panel {
    pub fn new(is_panel: bool) -> Panel {
        Panel { is_panel, sight: Mutex::default() }
    }

    /// Does `change`, and shows or hides the window if that follows from it.
    fn look(&self, app: &AppHandle, change: impl FnOnce(&mut Sight)) {
        // Held until the window is told, so that two threads tell it in the order they came in.
        let mut sight = self.sight.lock().unwrap_or_else(PoisonError::into_inner);
        let before = sight.is_visible();
        change(&mut sight);
        if sight.is_visible() != before
            && let Some(window) = app.get_webview_window("main")
        {
            // These fail only while the app shuts down.
            let _ = if before { window.hide() } else { window.show() };
        }
    }

    /// Writes a line to the host, if there is one. A host that is gone also ended our input, which
    /// is what ends FerGit, so a failed write needs no handling here.
    fn tell(&self, line: &str) {
        if self.is_panel {
            let mut out = std::io::stdout().lock();
            let _ = writeln!(out, "{line}").and_then(|()| out.flush());
        }
    }
}

/// Shows the panel: what it is to show is on the page. Does nothing outside a panel.
#[tauri::command]
#[specta::specta]
pub fn panel_ready(app: AppHandle, panel: State<'_, Panel>) {
    if panel.is_panel {
        panel.look(&app, |sight| sight.ready = true);
        panel.tell("ready");
    }
}

/// Hands the host a key press made in the panel, written like `ctrl+shift+g`. Does nothing outside
/// a panel.
#[tauri::command]
#[specta::specta]
pub fn panel_key(panel: State<'_, Panel>, chord: String) {
    // One press is one line, whatever the page sends.
    if !chord.chars().any(char::is_control) {
        panel.tell(&format!("key {chord}"));
    }
}

/// How long the app is given to end once its host is gone or has closed the
/// panel.
#[cfg(windows)]
const EXIT_TIMEOUT: Duration = Duration::from_secs(3);

/// Opens the panel in the host's window, hidden until [`panel_ready`], and follows the host.
#[cfg(windows)]
pub fn open(app: &tauri::App, args: &PanelArgs) -> tauri::Result<()> {
    use windows::Win32::Foundation::HWND;

    // Labelled like FerGit's own window, so the same capabilities apply.
    let window = WebviewWindowBuilder::new(app, "main", WebviewUrl::App(page(args).into()))
        .parent_raw(HWND(args.host as *mut _))
        .decorations(false)
        .shadow(false)
        .resizable(false)
        .focused(false)
        .visible(false)
        .build()?;
    let app = app.handle().clone();
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines().map_while(Result::ok) {
            // These fail only while the app shuts down.
            match HostLine::parse(&line) {
                Some(HostLine::Bounds { x, y, width, height }) => {
                    let _ = window.set_position(PhysicalPosition::new(x, y));
                    let _ = window.set_size(PhysicalSize::new(width, height));
                }
                Some(HostLine::Show) => app.state::<Panel>().look(&app, |sight| sight.hidden = false),
                Some(HostLine::Hide) => app.state::<Panel>().look(&app, |sight| sight.hidden = true),
                Some(HostLine::Focus) => {
                    let _ = window.as_ref().set_focus();
                }
                None => {}
            }
        }
        app.exit(0);
        // That takes a main thread that still answers. One that hangs must
        // not leave a process behind that nobody sees.
        std::thread::sleep(EXIT_TIMEOUT);
        std::process::exit(1);
    });
    Ok(())
}

/// Embedding in another program's window is only done on Windows.
#[cfg(not(windows))]
pub fn open(_app: &tauri::App, _args: &PanelArgs) -> tauri::Result<()> {
    Err(std::io::Error::new(std::io::ErrorKind::Unsupported, "panels are only supported on Windows").into())
}

/// The page with the repository in its query, where `ui/src/lib/panel.ts` finds it.
#[cfg(any(windows, test))]
fn page(args: &PanelArgs) -> String {
    let mut page = "index.html?panel=".to_owned();
    for byte in args.repository.to_string_lossy().bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => page.push(char::from(byte)),
            _ => page.push_str(&format!("%{byte:02X}")),
        }
    }
    page
}

#[cfg(any(windows, test))]
#[derive(Debug, PartialEq, Eq)]
enum HostLine {
    Bounds { x: i32, y: i32, width: u32, height: u32 },
    Focus,
    /// Be seen, or not: the host shows something else in the place of the panel.
    Show,
    Hide,
}

#[cfg(any(windows, test))]
impl HostLine {
    fn parse(line: &str) -> Option<HostLine> {
        let mut words = line.split_whitespace();
        match words.next()? {
            "bounds" => Some(HostLine::Bounds {
                x: words.next()?.parse().ok()?,
                y: words.next()?.parse().ok()?,
                width: words.next()?.parse().ok()?,
                height: words.next()?.parse().ok()?,
            }),
            "focus" => Some(HostLine::Focus),
            "show" => Some(HostLine::Show),
            "hide" => Some(HostLine::Hide),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(args: &[&str]) -> Option<PanelArgs> {
        PanelArgs::parse(args.iter().map(OsString::from))
    }

    #[test]
    fn only_a_window_and_a_repository_together_make_a_panel() {
        let panel = PanelArgs { host: 1312, repository: PathBuf::from(r"C:\my repo") };
        assert_eq!(args(&["--panel", "1312", "--repo", r"C:\my repo"]), Some(panel));
        for incomplete in [&[][..], &["--panel", "1312"], &["--repo", "x"], &["--panel", "x", "--repo", "x"]] {
            assert_eq!(args(incomplete), None, "{incomplete:?}");
        }
    }

    #[test]
    fn lines_the_panel_does_not_know_are_ignored() {
        let bounds = HostLine::Bounds { x: -4, y: 30, width: 640, height: 900 };
        assert_eq!(HostLine::parse("bounds -4 30 640 900"), Some(bounds));
        assert_eq!(HostLine::parse("focus"), Some(HostLine::Focus));
        assert_eq!(HostLine::parse("hide"), Some(HostLine::Hide));
        for unknown in ["", "bounds 1 2 3", "bounds 1 2 -3 4", "theme dark"] {
            assert_eq!(HostLine::parse(unknown), None, "{unknown}");
        }
    }

    #[test]
    fn a_panel_is_seen_once_it_is_ready_unless_the_host_hides_it() {
        let visible = |ready, hidden| Sight { ready, hidden }.is_visible();
        assert!(visible(true, false));
        assert!(!visible(false, false) && !visible(false, true) && !visible(true, true));
        assert!(!Sight::default().is_visible());
    }

    #[test]
    fn any_path_survives_the_query() {
        let args = PanelArgs { host: 1, repository: PathBuf::from(r"C:\a b\r&d#1\é") };
        assert_eq!(page(&args), "index.html?panel=C%3A%5Ca%20b%5Cr%26d%231%5C%C3%A9");
    }
}
