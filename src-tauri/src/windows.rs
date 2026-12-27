//! The app's windows, for files and sessions alike: `main`, `main-2`, `main-3`, …
//!
//! Each is an independent workspace — its own columns and tabs, kept by its
//! page under its own storage key — over the same indexed folders, settings
//! and backend. The labels of the open windows live in `session.json`, so every
//! window comes back on relaunch.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use oculus::config;
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

use crate::commands::{self, AppState};

pub fn is_main(label: &str) -> bool {
    label == "main" || label.starts_with("main-")
}

/// A tab on its way to another window, moved or copied there. The one message for every kind.
#[derive(serde::Serialize, serde::Deserialize, Clone)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum OpenTab {
    File {
        path: String,
        /// "source" or "preview".
        mode: String,
    },
    Session {
        /// What it opens, as the page's layout keeps it.
        session: serde_json::Value,
        /// A connected session handed over: its number here and its screen. The other window attaches
        /// to it (`session_attach`) instead of opening it again.
        #[serde(default)]
        live: Option<serde_json::Value>,
    },
}

/// What a window's page starts with, as `window.__KAIRO_INIT__`.
#[derive(serde::Serialize, Default)]
pub struct WindowInit {
    /// Start empty rather than restore the layout saved under this label: a
    /// label is reused once its window has closed, so a new window must not
    /// inherit an old one's tabs.
    pub fresh: bool,
    pub open: Option<OpenTab>,
    /// Run Check for Updates once the page has loaded: the menu item was chosen
    /// with no document window open, and an event sent now would find no page.
    pub check_updates: bool,
    /// Open the guide at this topic: Settings › About asked with no document window open.
    pub guide: Option<String>,
}

/// What a window would lose if it closed now.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Work {
    /// Names of the documents to ask about: unsaved, and not saved by themselves on the way out.
    pub files: Vec<String>,
    /// Titles of the connected terminals.
    pub terminals: Vec<String>,
    /// Titles of the database tabs with a change that waits for Commit: it is rolled back.
    pub changes: Vec<String>,
}

/// What the user chose for the unsaved documents of every window.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum QuitAnswer {
    Save,
    Discard,
}

/// A quit on its way through the windows. The first one asks for them all; the others then save or
/// give up their documents as it was answered, without a question of their own.
struct Quit {
    /// The windows still to come.
    queue: Vec<String>,
    /// The one at it now.
    asking: String,
    answer: Option<QuitAnswer>,
}

/// `quit-requested`, to one window.
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
struct QuitAsk {
    /// What all windows still to come would lose, this one's first.
    #[serde(flatten)]
    work: Work,
    restart: bool,
    /// The transfers under way, whichever window began them: quitting stops them.
    transfers: Vec<String>,
    /// Answered already, in another window.
    answer: Option<QuitAnswer>,
}

/// The work of these windows together, in their order.
fn work_of<'a>(work: &HashMap<String, Work>, labels: impl Iterator<Item = &'a String>) -> Work {
    let mut all = Work::default();
    for w in labels.filter_map(|l| work.get(l)) {
        all.files.extend(w.files.iter().cloned());
        all.terminals.extend(w.terminals.iter().cloned());
        all.changes.extend(w.changes.iter().cloned());
    }
    all
}

fn transfers(app: &AppHandle) -> Vec<String> {
    app.state::<skein_gui_lib::files::Files>().transfers()
}

/// The transfers that end if this window closes: Kairo ends with its last window.
pub fn transfers_ending_with(app: &AppHandle, label: &str) -> Vec<String> {
    let last = !app.webview_windows().keys().any(|l| l != label && l != crate::drawing::LABEL);
    if last { transfers(app) } else { Vec::new() }
}

/// The windows in the order they are asked: the one in front first, so that the question comes up
/// where the user is.
fn quit_order(labels: Vec<String>, recent: &[String]) -> Vec<String> {
    let mut order: Vec<String> = recent.iter().filter(|l| labels.contains(l)).cloned().collect();
    order.extend(labels.into_iter().filter(|l| !recent.contains(l)));
    order
}

pub struct Session {
    /// Open document windows, in opening order.
    labels: Mutex<Vec<String>>,
    /// Document windows by when they were last focused, most recent first: an
    /// app's windows stack in that order, so it says which is on top.
    recent: Mutex<Vec<String>>,
    /// Set while the app exits, so windows closing on the way out stay in the
    /// session for the next launch.
    quitting: AtomicBool,
    /// While quitting: who is asked and what was answered.
    quit: Mutex<Option<Quit>>,
    /// What each document window would lose, as its page last told it (`window_work`).
    work: Mutex<HashMap<String, Work>>,
    /// What was last dropped on each document window, until its page takes it (`take_drop`).
    dropped: Mutex<HashMap<String, Vec<PathBuf>>>,
    /// This quit is a restart into an update just installed (`request_restart`).
    restart: AtomicBool,
}

impl Session {
    pub fn load() -> Self {
        let mut labels: Vec<String> = config::session_path()
            .ok()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|s| serde_json::from_str::<Vec<String>>(&s).ok())
            .unwrap_or_default();
        labels.retain(|l| is_main(l));
        labels.dedup();
        if labels.is_empty() {
            labels.push("main".into());
        }
        Session {
            labels: Mutex::new(labels),
            recent: Mutex::new(Vec::new()),
            quitting: AtomicBool::new(false),
            quit: Mutex::new(None),
            work: Mutex::new(HashMap::new()),
            dropped: Mutex::new(HashMap::new()),
            restart: AtomicBool::new(false),
        }
    }

    pub fn labels(&self) -> Vec<String> {
        self.labels.lock().unwrap().clone()
    }

    /// The app is exiting to restart into an update (every window agreed).
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    pub fn restarting(&self) -> bool {
        self.restart.load(Ordering::SeqCst) && self.quitting.load(Ordering::SeqCst)
    }

    fn update(&self, f: impl FnOnce(&mut Vec<String>)) {
        let mut labels = self.labels.lock().unwrap();
        let before = labels.clone();
        f(&mut labels);
        if *labels == before {
            return;
        }
        let Ok(path) = config::session_path() else { return };
        let tmp = path.with_extension("json.tmp");
        if let Ok(json) = serde_json::to_string(&*labels) {
            if std::fs::write(&tmp, json).is_ok() {
                let _ = std::fs::rename(&tmp, &path);
            }
        }
    }
}

/// The lowest free label: `main`, then `main-2`, `main-3`, …
fn next_label(app: &AppHandle) -> String {
    (1..)
        .map(|n| if n == 1 { "main".to_string() } else { format!("main-{n}") })
        .find(|l| app.get_webview_window(l).is_none())
        .expect("an unused label")
}

fn main_windows(app: &AppHandle) -> Vec<WebviewWindow> {
    app.webview_windows().into_values().filter(|w| is_main(w.label())).collect()
}

/// The window the user is working in: the focused one, else the one focused last, else any.
pub fn current(app: &AppHandle) -> Option<WebviewWindow> {
    let windows = main_windows(app);
    if let Some(w) = windows.iter().find(|w| w.is_focused().unwrap_or(false)) {
        return Some(w.clone());
    }
    let recent = app.state::<Session>().recent.lock().unwrap().clone();
    recent.iter().find_map(|l| windows.iter().find(|w| w.label() == l)).or_else(|| windows.first()).cloned()
}

/// Every document window, the one the user is working in first.
pub fn all(app: &AppHandle) -> Vec<WebviewWindow> {
    let first = current(app).map(|w| w.label().to_string());
    let mut windows = main_windows(app);
    windows.sort_by_key(|w| (Some(w.label()) != first.as_deref(), w.label().to_string()));
    windows
}

/// Open a new, empty document window (or one holding `open`).
pub fn open_new(app: &AppHandle, open: Option<OpenTab>) -> tauri::Result<WebviewWindow> {
    let label = next_label(app);
    build(app, &label, WindowInit { fresh: true, open, ..Default::default() })
}

/// Create the document window `label`. Its size and position come back from
/// tauri-plugin-window-state when it has been open before; otherwise it is
/// offset from the window in use, the way new windows cascade on macOS.
pub fn build(app: &AppHandle, label: &str, init: WindowInit) -> tauri::Result<WebviewWindow> {
    let script = format!(
        "window.__KAIRO_INIT__ = {};",
        serde_json::to_string(&init).unwrap_or_else(|_| "{}".into())
    );
    let cascade = current(app).and_then(|w| {
        let scale = w.scale_factor().ok()?;
        let pos = w.outer_position().ok()?.to_logical::<f64>(scale);
        Some((pos.x + 28.0, pos.y + 28.0))
    });

    let builder = WebviewWindowBuilder::new(app, label, WebviewUrl::App("index.html".into()))
        .title("Kairo")
        .inner_size(1200.0, 780.0)
        .min_inner_size(800.0, 500.0)
        .resizable(true)
        .on_web_resource_request(|request, response| crate::drawing::policy(&request, response))
        .initialization_script(&script);
    let builder = match cascade {
        Some((x, y)) => builder.position(x, y),
        None => builder.center(),
    };
    #[cfg(target_os = "macos")]
    let builder = builder
        .transparent(true)
        .title_bar_style(tauri::TitleBarStyle::Overlay)
        .hidden_title(true);
    // Elsewhere the page draws the window's buttons in its own header (OCU-65).
    #[cfg(not(target_os = "macos"))]
    let builder = builder.decorations(false);
    let window = builder.build()?;

    let matte = app.state::<AppState>().app_cfg.lock().unwrap().matte_window;
    commands::apply_material(&window, matte);
    handle_drops(&window);
    save_geometry_on_change(&window);
    forget_when_closed(&window);
    track_focus(&window);
    app.state::<Session>().update(|labels| {
        if !labels.iter().any(|l| l == label) {
            labels.push(label.to_string());
        }
    });
    Ok(window)
}

/// A folder in a drag over, or a drop onto, a document window.
#[derive(serde::Serialize, Clone)]
struct DroppedFolder {
    /// As the drag carries it, so the page can tell it from the dropped files.
    path: String,
    /// Canonical: how the sidebar's tree names it.
    canonical: String,
    name: String,
    /// The indexed folder that already holds it: it's revealed, not added.
    inside: Option<String>,
    /// Why adding it failed (drops only).
    error: Option<String>,
}

fn describe_folder(state: &AppState, raw: &Path) -> Option<DroppedFolder> {
    let canonical = raw.canonicalize().ok().filter(|p| p.is_dir())?;
    let name = canonical
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| canonical.to_string_lossy().into_owned());
    Some(DroppedFolder {
        path: raw.to_string_lossy().into_owned(),
        inside: state.policy.root_of(&canonical).map(|r| r.to_string_lossy().into_owned()),
        canonical: canonical.to_string_lossy().into_owned(),
        name,
        error: None,
    })
}

/// Drops onto a document window. Dropping is the user choosing what they
/// dropped, so this is where those paths are trusted — never a path the page
/// passes back, or any script in it could index `/`:
/// - a file may be opened even outside the indexed folders (it is granted);
/// - a folder becomes an indexed folder, unless one already holds it.
///
/// The page hears `drag-folders` when a drag enters (to say what a drop would
/// do). It knows what was under the pointer: over a host's files the drop is an
/// upload, and nothing here is opened or indexed; anywhere else it calls
/// `take_drop`, which names no path, and hears `folders-dropped` once the
/// folders are handled.
fn handle_drops(window: &WebviewWindow) {
    let handle = window.app_handle().clone();
    let label = window.label().to_string();
    window.on_window_event(move |event| {
        let tauri::WindowEvent::DragDrop(drag) = event else { return };
        match drag {
            tauri::DragDropEvent::Enter { paths, .. } => {
                let state = handle.state::<AppState>();
                let folders: Vec<DroppedFolder> =
                    paths.iter().filter_map(|p| describe_folder(&state, p)).collect();
                let _ = handle.emit_to(label.as_str(), "drag-folders", folders);
            }
            tauri::DragDropEvent::Drop { paths, .. } => {
                handle.state::<Session>().dropped.lock().unwrap().insert(label.clone(), paths.clone());
            }
            _ => {}
        }
    });
}

/// The last drop on this window is for Kairo to open: its files are granted before this returns,
/// its folders are added after (see `handle_drops`). Each drop is taken once.
pub fn take_drop(app: &AppHandle, label: &str) {
    let Some(paths) = app.state::<Session>().dropped.lock().unwrap().remove(label) else { return };
    let state = app.state::<AppState>();
    for p in paths.iter().filter(|p| p.is_file()) {
        commands::grant_path(&state, p);
    }
    if !paths.iter().any(|p| p.is_dir()) {
        return;
    }
    // On a thread of its own: adding one waits on the database.
    let (handle, label) = (app.clone(), label.to_string());
    std::thread::spawn(move || {
        let state = handle.state::<AppState>();
        let mut folders = Vec::new();
        // One at a time, so a folder dropped with its own parent
        // is revealed in it rather than added twice.
        for p in &paths {
            let Some(mut f) = describe_folder(&state, p) else { continue };
            if f.inside.is_none() {
                if let Err(e) = commands::add_source(&handle, &state, PathBuf::from(&f.canonical)) {
                    f.error = Some(e);
                }
            }
            folders.push(f);
        }
        let _ = handle.emit_to(label.as_str(), "folders-dropped", folders);
    });
}

/// What is kept of a window between runs: everything but whether the system draws its frame. That is
/// the app's choice (`build`), and a state saved by a version with a frame would bring it back.
pub fn saved_state() -> tauri_plugin_window_state::StateFlags {
    use tauri_plugin_window_state::StateFlags;
    StateFlags::all() & !StateFlags::DECORATIONS
}

/// tauri-plugin-window-state only flushes to disk on a clean exit, so a crash —
/// or a kill, which is how the dev server restarts the app — loses the
/// geometry entirely. Persist shortly after any move/resize instead,
/// coalescing the event flood of a drag into a single write.
fn save_geometry_on_change(window: &WebviewWindow) {
    use tauri_plugin_window_state::AppHandleExt;

    let handle = window.app_handle().clone();
    let pending = Arc::new(AtomicBool::new(false));
    window.on_window_event(move |event| {
        if !matches!(event, tauri::WindowEvent::Moved(_) | tauri::WindowEvent::Resized(_)) {
            return;
        }
        if pending.swap(true, Ordering::SeqCst) {
            return; // a write is already scheduled
        }
        let handle = handle.clone();
        let pending = pending.clone();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(600));
            pending.store(false, Ordering::SeqCst);
            // The save MUST run on the main thread. save_window_state holds the
            // plugin's state mutex while reading window geometry, and geometry
            // reads are serviced by the main thread — so doing this from a
            // worker deadlocks against the plugin's own main-thread handlers
            // (reproducible by opening the settings window mid-save).
            let inner = handle.clone();
            let _ = handle.run_on_main_thread(move || {
                let _ = inner.save_window_state(saved_state());
            });
        });
    });
}

/// The document window to bring forward: the one in use, or, with none open
/// (only Settings, say), the last one back, as a click on the Dock icon does.
pub fn front(app: &AppHandle) -> tauri::Result<WebviewWindow> {
    if let Some(w) = current(app) {
        return Ok(w);
    }
    reopen(app, WindowInit::default())
}

/// With no document window open: the last one back, starting with `init`.
pub fn reopen(app: &AppHandle, init: WindowInit) -> tauri::Result<WebviewWindow> {
    let label = app.state::<Session>().labels().into_iter().next().unwrap_or_else(|| "main".into());
    build(app, &label, init)
}

/// Kairo was started again while running (Linux, through the single-instance
/// plugin): with `--new-window` (the launcher's action) a new window opens;
/// otherwise the window in use comes forward, or, with none open (only
/// Settings, say), the last one comes back, as a click on the Dock icon does.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn second_launch(app: &AppHandle, new_window: bool) {
    let window = if new_window { open_new(app, None) } else { front(app) };
    match window {
        Ok(w) => {
            let _ = w.unminimize();
            let _ = w.set_focus();
        }
        Err(e) => oculus::say_err!("could not open a window: {e}"),
    }
}

/// Keep `Session::recent` in the order the windows were last focused.
fn track_focus(window: &WebviewWindow) {
    let handle = window.app_handle().clone();
    let label = window.label().to_string();
    window.on_window_event(move |event| {
        let session = handle.state::<Session>();
        let mut recent = session.recent.lock().unwrap();
        match event {
            tauri::WindowEvent::Focused(true) => {
                recent.retain(|l| *l != label);
                recent.insert(0, label.clone());
            }
            tauri::WindowEvent::Destroyed => recent.retain(|l| *l != label),
            _ => {}
        }
    });
}

// ── A tab dropped outside its window ────────────────────────────────────────
// The page reports where the pointer let go, in its own (client) coordinates.
// The screen point is worked out here from the window's own position rather
// than taken from the page's `screenX`, which WebKitGTK does not get right.
// Everything is in logical points, each window converted with its own scale,
// so windows on screens of different density compare correctly. (On Wayland a
// window does not know where it is: every position reads 0, so a drop there
// opens a window at the usual place and never finds another one.)

/// A document window's frame on screen, in logical points.
#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    pub label: String,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Frame {
    fn holds(&self, x: f64, y: f64) -> bool {
        x >= self.x && x < self.x + self.width && y >= self.y && y < self.y + self.height
    }
}

/// The window under the point `(x, y)`: of the frames that hold it, the one
/// focused most recently (`recent`, most recent first), which is the one on
/// top; a window never focused comes after those that were.
pub fn window_at(frames: &[Frame], recent: &[String], x: f64, y: f64) -> Option<String> {
    frames
        .iter()
        .filter(|f| f.holds(x, y))
        .min_by_key(|f| recent.iter().position(|l| *l == f.label).unwrap_or(usize::MAX))
        .map(|f| f.label.clone())
}

/// Where a dropped tab went.
#[derive(serde::Serialize, Debug, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum DropOutcome {
    /// Into another open window, which places it where the pointer is.
    Moved,
    /// Into a new window opened at the pointer.
    Opened,
}

/// What a window hears when a tab is dropped on it from another window: the tab,
/// and the point in its own client coordinates.
#[derive(serde::Serialize, Clone)]
struct ReceivedTab {
    tab: OpenTab,
    x: f64,
    y: f64,
}

fn frame_of(w: &WebviewWindow, inner: bool) -> Option<Frame> {
    let scale = w.scale_factor().ok()?;
    let (pos, size) = if inner {
        (w.inner_position().ok()?, w.inner_size().ok()?)
    } else {
        (w.outer_position().ok()?, w.outer_size().ok()?)
    };
    let pos = pos.to_logical::<f64>(scale);
    let size = size.to_logical::<f64>(scale);
    Some(Frame { label: w.label().to_string(), x: pos.x, y: pos.y, width: size.width, height: size.height })
}

/// A tab of `from` was let go at `(client_x, client_y)`, outside that window's
/// page. Over another document window it moves there; anywhere else it opens
/// in a new window under the pointer. The page has already asked about unsaved
/// changes, and drops its own tab only once this succeeds.
pub fn drop_tab(app: &AppHandle, from: &WebviewWindow, tab: OpenTab, client_x: f64, client_y: f64) -> Result<DropOutcome, String> {
    let page = frame_of(from, true).ok_or("the window's position is unknown")?;
    let (x, y) = (page.x + client_x, page.y + client_y);

    let others: Vec<(Frame, WebviewWindow)> = main_windows(app)
        .into_iter()
        .filter(|w| w.label() != from.label())
        .filter(|w| w.is_visible().unwrap_or(false) && !w.is_minimized().unwrap_or(false))
        .filter_map(|w| Some((frame_of(&w, false)?, w)))
        .collect();
    let frames: Vec<Frame> = others.iter().map(|(f, _)| f.clone()).collect();
    let recent = app.state::<Session>().recent.lock().unwrap().clone();

    if let Some(label) = window_at(&frames, &recent, x, y) {
        let target = others.into_iter().find(|(f, _)| f.label == label).map(|(_, w)| w).ok_or("window gone")?;
        let inner = frame_of(&target, true).ok_or("the window's position is unknown")?;
        let _ = target.set_focus();
        app.emit_to(target.label(), "tab-received", ReceivedTab { tab, x: x - inner.x, y: y - inner.y })
            .map_err(|e| e.to_string())?;
        return Ok(DropOutcome::Moved);
    }

    let window = open_new(app, Some(tab)).map_err(|e| e.to_string())?;
    // After build: a label used before gets its old place back from the
    // window-state plugin while it is built, and the drop point must win.
    // The pointer lands on the new window's title bar, near its left end.
    let _ = window.set_position(tauri::LogicalPosition::new(x - 120.0, y - 14.0));
    let _ = window.set_focus();
    Ok(DropOutcome::Opened)
}

/// A window the user closes leaves the session — unless it was the last one
/// (closing it ends the app, and it should come back next time) or the app is
/// quitting.
fn forget_when_closed(window: &WebviewWindow) {
    let handle = window.app_handle().clone();
    let label = window.label().to_string();
    window.on_window_event(move |event| {
        if !matches!(event, tauri::WindowEvent::Destroyed) {
            return;
        }
        skein_gui_lib::windows::closed(&handle, &label);
        let session = handle.state::<Session>();
        let others = main_windows(&handle).iter().any(|w| w.label() != label);
        if others && !session.quitting.load(Ordering::SeqCst) {
            session.update(|labels| labels.retain(|l| *l != label));
        }
        session.work.lock().unwrap().remove(&label);
        // A window closed while being asked about quitting answers "yes", for itself.
        let asking = session.quit.lock().unwrap().as_ref().map(|q| q.asking.clone());
        if asking.as_deref() == Some(&label) {
            ask_next(&handle);
        }
    });
}

/// `terminate:` from macOS (the app menu's Quit is Kairo's own, but the Dock tile's Quit, logging
/// out and a quit Apple Event go there; see dock.rs): true lets it through, when Kairo is already
/// exiting after every window agreed; otherwise the windows are asked first (`request_quit`) and
/// this terminate is cancelled, the app exiting by itself once they all agree.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn should_terminate(app: &AppHandle) -> bool {
    if app.state::<Session>().quitting.load(Ordering::SeqCst) {
        return true;
    }
    request_quit(app);
    false
}

/// A window's page says what it would lose now.
pub fn set_work(app: &AppHandle, label: &str, work: Work) {
    app.state::<Session>().work.lock().unwrap().insert(label.to_string(), work);
}

/// Quit: one question for the unsaved documents and the connected terminals of all windows, asked by
/// the window in front. Each window then saves or gives up its own (its page answers with
/// `confirm_quit` or `cancel_quit`), and the app exits once all agree.
pub fn request_quit(app: &AppHandle) {
    let session = app.state::<Session>();
    {
        let mut quit = session.quit.lock().unwrap();
        if let Some(Quit { asking, .. }) = quit.as_ref() {
            // Already asking: bring that window forward again.
            if let Some(w) = app.get_webview_window(asking) {
                let _ = w.set_focus();
            }
            return;
        }
        let queue = quit_order(session.labels(), &session.recent.lock().unwrap());
        *quit = Some(Quit { queue, asking: String::new(), answer: None });
    }
    ask_next(app);
}

/// Restart into an update just installed (updates.rs): asked like Quit; once all agree, the new version starts
/// (on macOS in front: `relaunch`). Cancelled, the windows hear `restart-cancelled`.
pub fn request_restart(app: &AppHandle) {
    app.state::<Session>().restart.store(true, Ordering::SeqCst);
    request_quit(app);
}

fn ask_next(app: &AppHandle) {
    let session = app.state::<Session>();
    let next = {
        let mut quit = session.quit.lock().unwrap();
        let Some(q) = quit.as_mut() else { return };
        loop {
            if q.queue.is_empty() {
                *quit = None;
                break None;
            }
            q.asking = q.queue.remove(0);
            if let Some(w) = app.get_webview_window(&q.asking) {
                let work = work_of(&session.work.lock().unwrap(), std::iter::once(&q.asking).chain(&q.queue));
                break Some((w, QuitAsk { work, transfers: transfers(app), restart: session.restart.load(Ordering::SeqCst), answer: q.answer }));
            }
        }
    };
    match next {
        Some((w, ask)) => {
            let _ = w.unminimize();
            let _ = w.set_focus();
            let _ = app.emit_to(w.label(), "quit-requested", ask);
        }
        None => {
            session.quitting.store(true, Ordering::SeqCst);
            if session.restart.load(Ordering::SeqCst) {
                // It exits, and the exit starts the app again, once the exit events have run
                // (the window-state plugin saves on them). macOS: `relaunch`, from lib.rs's
                // RunEvent::Exit; elsewhere Tauri's restart.
                #[cfg(target_os = "macos")]
                app.exit(0);
                #[cfg(not(target_os = "macos"))]
                app.request_restart();
            } else {
                app.exit(0);
            }
        }
    }
}

/// macOS: start Kairo again, in front, as this one exits to restart into an update (OCU-56).
/// Tauri's own restart (2.12.6 and later) runs `open -n -g`, which leaves the new Kairo behind the
/// other apps (Skein's Mac test, 2026-12-18) although the user has just chosen Install and Restart.
/// `open` passes this process's environment and arguments on. Not in a bundle (a dev build), or
/// if `open` fails: Tauri's restart. The same as Skein's (src-tauri/src/windows.rs, SKEIN-57).
#[cfg(target_os = "macos")]
pub fn relaunch(app: &AppHandle) {
    if let Some(bundle) = std::env::current_exe().ok().and_then(|exe| app_bundle(&exe)) {
        let started = std::process::Command::new("/usr/bin/open")
            .arg("-n")
            .arg(&bundle)
            .arg("--args")
            .args(std::env::args_os().skip(1))
            .stdin(std::process::Stdio::null())
            .output();
        match started {
            Ok(o) if o.status.success() => return,
            Ok(o) => oculus::say_err!("kairo: could not start again: {}", String::from_utf8_lossy(&o.stderr).trim()),
            Err(e) => oculus::say_err!("kairo: could not start again: {e}"),
        }
    }
    tauri::process::restart(&app.env());
}

/// The `….app` that holds the binary `exe` (`….app/Contents/MacOS/<binary>`); None outside one.
pub(crate) fn app_bundle(exe: &Path) -> Option<PathBuf> {
    let macos = exe.parent()?;
    let contents = macos.parent()?;
    if macos.file_name()? != "MacOS" || contents.file_name()? != "Contents" {
        return None;
    }
    contents.parent().map(Path::to_path_buf)
}

/// The window being asked agreed to quit: move on to the next.
pub fn quit_approved(app: &AppHandle, label: &str, answer: QuitAnswer) {
    {
        let session = app.state::<Session>();
        let mut quit = session.quit.lock().unwrap();
        match quit.as_mut() {
            Some(q) if q.asking == label => q.answer = q.answer.or(Some(answer)),
            _ => return,
        }
    }
    ask_next(app);
}

/// A window cancelled: stay open. A restart into an update is put off: the
/// update is installed already, and starts the next time Kairo opens.
pub fn quit_cancelled(app: &AppHandle) {
    let session = app.state::<Session>();
    *session.quit.lock().unwrap() = None;
    if session.restart.swap(false, Ordering::SeqCst) {
        let _ = app.emit("restart-cancelled", ());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn labels(l: &[&str]) -> Vec<String> {
        l.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn the_window_in_front_asks_first() {
        let open = labels(&["main", "main-2", "main-3"]);
        assert_eq!(quit_order(open.clone(), &labels(&["main-3", "gone", "main"])), labels(&["main-3", "main", "main-2"]));
        assert_eq!(quit_order(open.clone(), &[]), open);
    }

    #[test]
    fn the_question_holds_what_every_window_would_lose() {
        let work = HashMap::from([
            ("main".to_string(), Work { files: labels(&["a.md"]), terminals: labels(&["zsh"]), changes: vec![] }),
            ("main-2".to_string(), Work { files: labels(&["b.md"]), terminals: labels(&["web1", "db1"]), changes: labels(&["shop"]) }),
            ("main-3".to_string(), Work { files: labels(&["c.md"]), ..Work::default() }),
        ]);
        let ask = QuitAsk { work: work_of(&work, labels(&["main-2", "unknown", "main"]).iter()), transfers: labels(&["a.iso to web1"]), restart: false, answer: None };
        assert_eq!(
            serde_json::to_value(&ask).unwrap(),
            serde_json::json!({"files": ["b.md", "a.md"], "terminals": ["web1", "db1", "zsh"], "changes": ["shop"], "transfers": ["a.iso to web1"], "restart": false, "answer": null})
        );
        assert_eq!(serde_json::to_value(QuitAnswer::Discard).unwrap(), "discard");
    }

    fn frame(label: &str, x: f64, y: f64, width: f64, height: f64) -> Frame {
        Frame { label: label.into(), x, y, width, height }
    }

    #[test]
    fn the_bundle_of_the_running_binary() {
        let b = |s: &str| app_bundle(Path::new(s)).map(|p| p.display().to_string());
        assert_eq!(b("/Applications/Kairo.app/Contents/MacOS/oculus-gui").as_deref(), Some("/Applications/Kairo.app"));
        assert_eq!(b("/tmp/x/Kairo Test.app/Contents/MacOS/kairo").as_deref(), Some("/tmp/x/Kairo Test.app"));
        assert_eq!(b("/home/me/oculus/target/debug/oculus-gui"), None);
        assert_eq!(b("/opt/Kairo.app/Contents/Resources/kairo-regex-java"), None);
        assert_eq!(b("kairo"), None);
    }

    #[test]
    fn no_window_under_the_point() {
        let frames = [frame("main", 0.0, 0.0, 800.0, 600.0)];
        assert_eq!(window_at(&frames, &[], 900.0, 100.0), None);
        assert_eq!(window_at(&[], &[], 10.0, 10.0), None);
    }

    #[test]
    fn the_frame_holding_the_point() {
        let frames = [frame("main", 0.0, 0.0, 800.0, 600.0), frame("main-2", 1000.0, 0.0, 800.0, 600.0)];
        assert_eq!(window_at(&frames, &[], 1200.0, 300.0).as_deref(), Some("main-2"));
        // The right and bottom edges belong to what is beyond them.
        assert_eq!(window_at(&frames, &[], 800.0, 10.0), None);
        assert_eq!(window_at(&frames, &[], 10.0, 600.0), None);
    }

    #[test]
    fn overlapping_windows_the_last_focused_is_on_top() {
        let frames = [frame("main", 0.0, 0.0, 800.0, 600.0), frame("main-2", 100.0, 100.0, 800.0, 600.0)];
        let recent = vec!["main-2".to_string(), "main".to_string()];
        assert_eq!(window_at(&frames, &recent, 400.0, 300.0).as_deref(), Some("main-2"));
        let recent = vec!["main".to_string(), "main-2".to_string()];
        assert_eq!(window_at(&frames, &recent, 400.0, 300.0).as_deref(), Some("main"));
    }

    #[test]
    fn a_window_never_focused_comes_after_those_that_were() {
        let frames = [frame("main-3", 0.0, 0.0, 800.0, 600.0), frame("main", 0.0, 0.0, 800.0, 600.0)];
        let recent = vec!["main".to_string()];
        assert_eq!(window_at(&frames, &recent, 10.0, 10.0).as_deref(), Some("main"));
    }

    #[test]
    fn negative_coordinates_on_a_screen_left_of_the_main_one() {
        let frames = [frame("main-2", -1440.0, 0.0, 1200.0, 800.0)];
        assert_eq!(window_at(&frames, &[], -700.0, 400.0).as_deref(), Some("main-2"));
    }

    #[test]
    fn a_tab_on_its_way_says_its_kind() {
        let file = r#"{"kind":"file","path":"/a.md","mode":"preview"}"#;
        let copy = r#"{"kind":"session","session":{"kind":"ssh","target":"lab","title":"lab"}}"#;
        assert!(matches!(serde_json::from_str::<OpenTab>(file).unwrap(), OpenTab::File { path, .. } if path == "/a.md"));
        let OpenTab::Session { session, live } = serde_json::from_str(copy).unwrap() else { panic!("not a session") };
        assert_eq!((session["target"].as_str(), live), (Some("lab"), None));
        assert!(serde_json::from_str::<OpenTab>(r#"{"path":"/a.md","mode":"source"}"#).is_err());
        assert_eq!(serde_json::to_string(&serde_json::from_str::<OpenTab>(file).unwrap()).unwrap(), file);
    }

    #[test]
    fn the_outcome_reads_as_a_word() {
        assert_eq!(serde_json::to_string(&DropOutcome::Moved).unwrap(), "\"moved\"");
        assert_eq!(serde_json::to_string(&DropOutcome::Opened).unwrap(), "\"opened\"");
    }
}
