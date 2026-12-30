//! Diagrams are drawn in a window of their own that is never shown (docs/one-app/PLAN.md §2.2).
//!
//! Mermaid and PlantUML run on text from documents, and PlantUML needs WebAssembly. Away from the
//! app's own page they can do nothing: this window may call one command, `drawing_done`, keeps no
//! storage and does not see the app's. A large diagram no longer stops the typing either.
//!
//! The page (ui/engine.html) is told what to draw by `eval`, so it needs no permission to listen.

use std::sync::Mutex;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, State, WebviewUrl, WebviewWindow, WebviewWindowBuilder};
use tokio::sync::oneshot;

/// The window's label. tauri-plugin-window-state must not know it: it would show the window.
pub const LABEL: &str = "drawing";
const PAGE: &str = "/engine.html";

/// The page's own policy. `wasm-unsafe-eval`: PlantUML lays out classes, states and others with
/// Graphviz, as WebAssembly. No images and no network: a drawing has no business with either.
const POLICY: &str = "default-src 'none'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self' 'unsafe-inline'; \
     font-src 'self' data:; img-src data:; connect-src ipc: http://ipc.localhost; \
     object-src 'none'; frame-src 'none'; base-uri 'none'; form-action 'none'";

/// How long the page may take to load, and to draw one diagram. In the app's own page a diagram that
/// never ended froze Kairo; here its window is closed, and the next diagram gets a new one.
const LOAD_LIMIT: Duration = Duration::from_secs(30);
const DRAW_LIMIT: Duration = Duration::from_secs(60);

/// How long after its last diagram the window stays: with an engine loaded it takes 40 to 140 MB (OCU-86). The
/// next diagram opens it again.
fn idle_limit() -> Duration {
    // The check in the real app does not wait for minutes (ci/app/memory.mjs).
    #[cfg(debug_assertions)]
    if let Some(ms) = std::env::var("KAIRO_DRAWING_IDLE_MS").ok().and_then(|v| v.parse().ok()) {
        return Duration::from_millis(ms);
    }
    Duration::from_secs(5 * 60)
}

type Answer = Result<String, String>;

#[derive(Default)]
pub struct Drawing {
    /// One diagram at a time, for the whole app: both engines keep state while they draw.
    turn: tokio::sync::Mutex<()>,
    /// What the window owes an answer to: its number, and who waits. Number 0 is "loaded".
    waiting: Mutex<Option<(u32, oneshot::Sender<Answer>)>>,
    last: std::sync::atomic::AtomicU32,
    /// The window is there without its page (Linux, `put_away`).
    empty: std::sync::atomic::AtomicBool,
}

impl Drawing {
    fn expect(&self, id: u32) -> oneshot::Receiver<Answer> {
        let (tx, rx) = oneshot::channel();
        *self.waiting.lock().unwrap() = Some((id, tx));
        rx
    }

    /// An answer from the window. One that nobody waits for any more is dropped.
    fn answer(&self, id: u32, answer: Answer) {
        let mut waiting = self.waiting.lock().unwrap();
        if waiting.as_ref().is_some_and(|(expected, _)| *expected == id) {
            if let Some((_, tx)) = waiting.take() {
                let _ = tx.send(answer);
            }
        }
    }
}

#[derive(Deserialize, Serialize, Clone, Copy)]
#[serde(rename_all = "lowercase")]
pub enum Lang {
    Mermaid,
    PlantUml,
}

/// A diagram to draw; the page's `Job` (ui/src/lib/drawing.ts).
#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Job {
    lang: Lang,
    source: String,
    /// "light" or "dark", and the look in it (ui/src/lib/diagramLooks.ts).
    theme: String,
    look: Option<String>,
    /// Mermaid's labels as HTML (false: as SVG text, for a PNG).
    html_labels: bool,
}

/// The call the page is given. JSON is a JavaScript expression, whatever the text in it.
fn call(id: u32, job: &Job) -> Result<String, String> {
    let args = serde_json::to_string(&(id, job)).map_err(|e| e.to_string())?;
    Ok(format!("window.__draw(...{args})"))
}

/// Draw a diagram: its SVG, not yet sanitised, or the engine's message.
#[tauri::command]
pub async fn draw_diagram(job: Job, app: AppHandle, state: State<'_, Drawing>) -> Answer {
    let _turn = state.turn.lock().await;
    let window = window(&app, &state).await?;
    let id = state.last.fetch_add(1, std::sync::atomic::Ordering::Relaxed).wrapping_add(1).max(1);
    let answer = state.expect(id);
    window.eval(call(id, &job)?).map_err(|e| e.to_string())?;
    close_when_idle(&app, id);
    match tokio::time::timeout(DRAW_LIMIT, answer).await {
        Ok(Ok(answer)) => answer,
        _ => {
            put_away(&app).await;
            Err(format!("The diagram was not drawn within {} seconds, so its drawing was stopped.", DRAW_LIMIT.as_secs()))
        }
    }
}

/// The drawing window's only command: diagram `id` as SVG, or why it could not be drawn.
#[tauri::command]
pub fn drawing_done(id: u32, ok: bool, value: String, state: State<'_, Drawing>) {
    state.answer(id, if ok { Ok(value) } else { Err(value) });
}

/// The window, made with the first diagram: most sessions never draw one.
async fn window(app: &AppHandle, state: &Drawing) -> Result<WebviewWindow, String> {
    if let Some(w) = app.get_webview_window(LABEL) {
        if !state.empty.swap(false, std::sync::atomic::Ordering::Relaxed) {
            return Ok(w);
        }
        let loaded = state.expect(0);
        w.reload().map_err(|e| e.to_string())?;
        return when_loaded(app, w, loaded).await;
    }
    let loaded = state.expect(0);
    let builder = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App(PAGE.trim_start_matches('/').into()))
        .title("Kairo Drawing")
        .visible(false)
        .focused(false)
        .skip_taskbar(true)
        // A storage of its own, gone with the window. On Linux Tauri serves the app's pages once per
        // storage folder: without another folder this one would find none.
        .incognito(true)
        .data_directory(std::env::temp_dir().join("kairo-drawing"))
        // macOS puts the page of a hidden window to sleep.
        .background_throttling(tauri::utils::config::BackgroundThrottlingPolicy::Disabled)
        .on_web_resource_request(|request, response| policy(&request, response));
    let window = builder.build().map_err(|e| format!("The drawing window could not be opened: {e}"))?;
    // The last document window may have closed meanwhile: this one alone must not keep Kairo running.
    close_if_alone(app, None);
    when_loaded(app, window, loaded).await
}

async fn when_loaded(app: &AppHandle, window: WebviewWindow, loaded: oneshot::Receiver<Answer>) -> Result<WebviewWindow, String> {
    match tokio::time::timeout(LOAD_LIMIT, loaded).await {
        Ok(Ok(_)) => Ok(window),
        _ => {
            put_away(app).await;
            Err("The drawing window did not load.".into())
        }
    }
}

/// Put the window away `idle_limit` from now, unless another diagram than `id` was asked for by then.
fn close_when_idle(app: &AppHandle, id: u32) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(idle_limit()).await;
        let state = app.state::<Drawing>();
        // Held meanwhile: a diagram asked for just now waits, and gets a new page.
        let _turn = state.turn.lock().await;
        if state.last.load(std::sync::atomic::Ordering::Relaxed) == id {
            put_away(&app).await;
        }
    });
}

/// Give back what the page takes, also when it is stuck. Closes the window, and waits until its label is free again.
#[cfg(not(target_os = "linux"))]
async fn put_away(app: &AppHandle) {
    if let Some(w) = app.get_webview_window(LABEL) {
        let _ = w.destroy();
    }
    for _ in 0..100 {
        if app.get_webview_window(LABEL).is_none() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// The same on Linux, where the window stays, without its page's process: a window opened again would not get its page
/// (Tauri serves the app's pages once per storage folder), and each new storage leaves a network process behind.
#[cfg(target_os = "linux")]
async fn put_away(app: &AppHandle) {
    use webkit2gtk::WebViewExt;
    if let Some(w) = app.get_webview_window(LABEL) {
        app.state::<Drawing>().empty.store(true, std::sync::atomic::Ordering::Relaxed);
        let _ = w.with_webview(|page| page.inner().terminate_web_process());
    }
}

/// Closing the last window ends Kairo, and a hidden one would stop that. `closed`: the window just
/// destroyed, which may still be listed.
pub fn close_if_alone(app: &AppHandle, closed: Option<&str>) {
    let labels: Vec<String> = app.webview_windows().into_keys().collect();
    if alone(&labels, closed) {
        if let Some(w) = app.get_webview_window(LABEL) {
            let _ = w.destroy();
        }
    }
}

fn alone(labels: &[String], closed: Option<&str>) -> bool {
    closed != Some(LABEL) && labels.iter().all(|l| l == LABEL || Some(l.as_str()) == closed)
}

/// The policy of a page, by the page asked for and not by the window: tauri.conf.json has one for the
/// whole app, and on Linux the first window's handler serves every window of the same storage. So
/// every window is built with this handler.
pub fn policy(
    request: &tauri::http::Request<Vec<u8>>,
    response: &mut tauri::http::Response<std::borrow::Cow<'static, [u8]>>,
) {
    if request.uri().path() == PAGE {
        response.headers_mut().insert("Content-Security-Policy", tauri::http::HeaderValue::from_static(POLICY));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answered(rx: &mut oneshot::Receiver<Answer>) -> Option<Answer> {
        rx.try_recv().ok()
    }

    #[test]
    fn an_answer_reaches_who_waits_for_it_and_no_one_else() {
        let d = Drawing::default();
        let mut rx = d.expect(7);
        d.answer(6, Ok("late".into()));
        assert_eq!(answered(&mut rx), None);
        d.answer(7, Ok("<svg/>".into()));
        assert_eq!(answered(&mut rx), Some(Ok("<svg/>".into())));
        d.answer(7, Ok("again".into()));
    }

    #[test]
    fn a_source_cannot_leave_its_quotes() {
        let source = "a\"); alert(1); (\"\n</script>\u{2028}\\";
        let job = Job { lang: Lang::PlantUml, source: source.into(), theme: "dark".into(), look: None, html_labels: true };
        let js = call(3, &job).unwrap();
        let args = js.strip_prefix("window.__draw(...").and_then(|s| s.strip_suffix(')')).unwrap();
        let v: serde_json::Value = serde_json::from_str(args).unwrap();
        assert_eq!(v[0], 3);
        assert_eq!(v[1]["source"], source);
        assert_eq!(v[1]["lang"], "plantuml");
        assert_eq!(v[1]["htmlLabels"], true);
    }

    #[test]
    fn the_drawing_window_does_not_outlive_the_others() {
        let l = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert!(alone(&l(&["drawing", "main"]), Some("main")));
        assert!(alone(&l(&["drawing"]), Some("main")));
        assert!(!alone(&l(&["drawing", "main", "settings"]), Some("main")));
        assert!(!alone(&l(&["drawing", "main"]), None));
        assert!(!alone(&l(&["drawing"]), Some("drawing")));
    }

    #[test]
    fn only_the_drawing_page_gets_its_own_policy() {
        let get = |path: &str| {
            let request = tauri::http::Request::builder().uri(format!("tauri://localhost{path}")).body(Vec::new()).unwrap();
            let mut response = tauri::http::Response::builder().header("Content-Security-Policy", "the app's").body(Vec::new().into()).unwrap();
            policy(&request, &mut response);
            let all: Vec<_> = response.headers().get_all("Content-Security-Policy").iter().collect();
            assert_eq!(all.len(), 1);
            all[0].to_str().unwrap().to_string()
        };
        assert_eq!(get("/engine.html"), POLICY);
        assert_eq!(get("/index.html"), "the app's");
        assert_eq!(get("/"), "the app's");
    }
}
