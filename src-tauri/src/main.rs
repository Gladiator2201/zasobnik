#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod logic;
mod win;

use logic::{Action, GrokWatch, Mode, WAction, WState, Watcher};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, PhysicalPosition, PhysicalSize, WebviewWindow};

struct AppState {
    mode: Mutex<Mode>,
    shown: AtomicBool,
    follow_grok: AtomicBool,
    autostart: AtomicBool,
    grok_seen: AtomicBool,
    watcher: Mutex<Watcher>,
    started: Instant,
    /// zapamietana pozycja zwitka (lewy gorny rog, piksele fizyczne); None = prawy gorny rog
    pill_pos: Mutex<Option<(i32, i32)>>,
    drag: Mutex<Option<DragState>>,
}

struct DragState {
    cursor: (i32, i32),
    origin: (i32, i32),
    moved: bool,
}

fn pill_pos_file(app: &AppHandle) -> Option<std::path::PathBuf> {
    app.path().app_data_dir().ok().map(|d| d.join("zwitek_pozycja.txt"))
}

fn load_pill_pos(app: &AppHandle) -> Option<(i32, i32)> {
    let s = std::fs::read_to_string(pill_pos_file(app)?).ok()?;
    let mut it = s.split_whitespace();
    Some((it.next()?.parse().ok()?, it.next()?.parse().ok()?))
}

fn save_pill_pos(app: &AppHandle, pos: Option<(i32, i32)>) {
    let Some(f) = pill_pos_file(app) else { return };
    match pos {
        Some((x, y)) => {
            if let Some(d) = f.parent() { let _ = std::fs::create_dir_all(d); }
            let _ = std::fs::write(f, format!("{} {}", x, y));
        }
        None => { let _ = std::fs::remove_file(f); }
    }
}

/// Gdzie postawic zwitek: zapamietana pozycja (dosunieta do ekranu) albo prawy gorny rog.
fn pill_rect(saved: Option<(i32, i32)>, work: logic::Rect, scale: f64) -> logic::Rect {
    let def = logic::layout_pill(work, scale);
    if let Some(s) = saved {
        let (screens, works) = win::all_monitors();
        if let Some((x, y)) = logic::place_saved_pill(s, def.w, def.h, &screens, &works) {
            return logic::Rect { x, y, w: def.w, h: def.h };
        }
    }
    def
}

fn now_ms(app: &AppHandle) -> u64 {
    app.state::<AppState>().started.elapsed().as_millis() as u64
}

fn main_window(app: &AppHandle) -> Option<WebviewWindow> {
    app.get_webview_window("main")
}

fn raw_hwnd(w: &WebviewWindow) -> Option<*mut std::ffi::c_void> {
    #[cfg(windows)]
    { w.hwnd().ok().map(|h| h.0 as *mut std::ffi::c_void) }
    #[cfg(not(windows))]
    { let _ = w; None }
}

/// Punkt odniesienia do wyboru monitora: srodek widocznego okna albo kursor myszy.
fn anchor_point(w: &WebviewWindow) -> (i32, i32) {
    if w.is_visible().unwrap_or(false) {
        if let (Ok(p), Ok(s)) = (w.outer_position(), w.outer_size()) {
            return (p.x + s.width as i32 / 2, p.y + s.height as i32 / 2);
        }
    }
    win::cursor_pos()
}

fn apply_mode(app: &AppHandle, mode: Mode) {
    let Some(w) = main_window(app) else { return };
    let (ax, ay) = anchor_point(&w);
    let (work, scale) = win::work_area_at(ax, ay);
    let r = match mode {
        Mode::Expanded => logic::layout_expanded(work, scale),
        Mode::Pill => {
            let saved = *app.state::<AppState>().pill_pos.lock().unwrap();
            pill_rect(saved, work, scale)
        }
    };
    let st = app.state::<AppState>();
    *st.mode.lock().unwrap() = mode;
    st.shown.store(true, Ordering::SeqCst);
    let _ = w.eval(&format!("window.zSetMode && window.zSetMode('{}')", mode.as_str()));
    let _ = w.unminimize();
    let _ = w.set_position(PhysicalPosition::new(r.x, r.y));
    let _ = w.set_size(PhysicalSize::new(r.w as u32, r.h as u32));
    // drugi raz - gdyby Windows przeskalowal okno po zmianie monitora (inne DPI)
    let _ = w.set_size(PhysicalSize::new(r.w as u32, r.h as u32));
    let _ = w.set_position(PhysicalPosition::new(r.x, r.y));
    let _ = w.show();
    let _ = w.set_always_on_top(true);
    if let Some(h) = raw_hwnd(&w) { win::force_topmost(h); }
    if mode == Mode::Expanded { let _ = w.set_focus(); }
}

fn hide_widget(app: &AppHandle) {
    app.state::<AppState>().shown.store(false, Ordering::SeqCst);
    if let Some(w) = main_window(app) { let _ = w.hide(); }
}

/// Reczne "Pokaz" (zasobnik systemowy, ponowne uruchomienie programu).
fn user_show(app: &AppHandle) {
    app.state::<AppState>().watcher.lock().unwrap().user_show();
    apply_mode(app, Mode::Expanded);
}

/// Reczne "Ukryj".
fn user_hide(app: &AppHandle) {
    app.state::<AppState>().watcher.lock().unwrap().user_hide();
    hide_widget(app);
}

/// Co 2 s: gdy widzet ma byc widoczny - ma byc widoczny i na wierzchu (zwitek nie moze sie schowac).
fn keep_visible(app: &AppHandle) {
    let st = app.state::<AppState>();
    if !st.shown.load(Ordering::SeqCst) { return; }
    let Some(w) = main_window(app) else { return };
    if w.is_minimized().unwrap_or(false) || !w.is_visible().unwrap_or(true) {
        let mode = *st.mode.lock().unwrap();
        apply_mode(app, mode);
        return;
    }
    if let Some(h) = raw_hwnd(&w) { win::force_topmost(h); }
}

#[tauri::command]
async fn collapse(app: AppHandle) { apply_mode(&app, Mode::Pill); }

#[tauri::command]
async fn expand(app: AppHandle) { apply_mode(&app, Mode::Expanded); }

/// Nacisniecie myszy na zwitku: zapamietaj punkt startu.
#[tauri::command]
fn pill_press(app: AppHandle) {
    let Some(w) = main_window(&app) else { return };
    let origin = w.outer_position().map(|p| (p.x, p.y)).unwrap_or((0, 0));
    *app.state::<AppState>().drag.lock().unwrap() = Some(DragState { cursor: win::cursor_pos(), origin, moved: false });
}

/// Ruch myszy z wcisnietym przyciskiem: po przekroczeniu progu przesuwaj zwitek za kursorem.
#[tauri::command]
fn pill_drag(app: AppHandle) {
    let st = app.state::<AppState>();
    let Some(w) = main_window(&app) else { return };
    let cur = win::cursor_pos();
    let mut d = st.drag.lock().unwrap();
    let Some(ds) = d.as_mut() else { return };
    let (dx, dy) = (cur.0 - ds.cursor.0, cur.1 - ds.cursor.1);
    let scale = w.scale_factor().unwrap_or(1.0);
    if !ds.moved && !logic::is_drag(dx, dy, scale) { return; }
    ds.moved = true;
    let (w0, h0) = w.outer_size().map(|s| (s.width as i32, s.height as i32)).unwrap_or((132, 66));
    let (work, _) = win::work_area_at(cur.0, cur.1);
    let (x, y) = logic::clamp_pill(ds.origin.0 + dx, ds.origin.1 + dy, w0, h0, work);
    let _ = w.set_position(PhysicalPosition::new(x, y));
}

/// Puszczenie myszy: zwraca true, gdy zwitek byl przeciagany (wtedy NIE otwieramy panelu).
#[tauri::command]
fn pill_release(app: AppHandle) -> bool {
    let st = app.state::<AppState>();
    let ds = st.drag.lock().unwrap().take();
    let Some(ds) = ds else { return false };
    if !ds.moved { return false; }
    if let Some(w) = main_window(&app) {
        if let Ok(p) = w.outer_position() {
            *st.pill_pos.lock().unwrap() = Some((p.x, p.y));
            save_pill_pos(&app, Some((p.x, p.y)));
            win::log_line(&format!("zwitek przesuniety na ({}, {})", p.x, p.y));
        }
    }
    true
}

/// "Zwitek do rogu": zapomnij zapamietana pozycje i wroc do prawego gornego rogu.
fn reset_pill_pos(app: &AppHandle) {
    *app.state::<AppState>().pill_pos.lock().unwrap() = None;
    save_pill_pos(app, None);
    let st = app.state::<AppState>();
    if st.shown.load(Ordering::SeqCst) && *st.mode.lock().unwrap() == Mode::Pill {
        apply_mode(app, Mode::Pill);
    }
}

#[tauri::command]
async fn hide(app: AppHandle) { user_hide(&app); }

#[tauri::command]
fn get_mode(state: tauri::State<AppState>) -> String { state.mode.lock().unwrap().as_str().to_string() }

#[tauri::command]
fn quit(app: AppHandle) { app.exit(0); }

#[derive(serde::Serialize)]
struct Settings { autostart: bool, follow_grok: bool, grok_seen: bool }

#[tauri::command]
fn get_settings(state: tauri::State<AppState>) -> Settings {
    Settings {
        autostart: state.autostart.load(Ordering::SeqCst),
        follow_grok: state.follow_grok.load(Ordering::SeqCst),
        grok_seen: state.grok_seen.load(Ordering::SeqCst),
    }
}

#[tauri::command]
fn set_follow_grok(state: tauri::State<AppState>, on: bool) { state.follow_grok.store(on, Ordering::SeqCst); }

#[tauri::command]
fn set_autostart(state: tauri::State<AppState>, on: bool) -> bool {
    win::set_autostart(on);
    let now = win::autostart_enabled();
    state.autostart.store(now, Ordering::SeqCst);
    now
}

/// Zapis kopii JSON na Pulpit (Stach zawsze zapisuje na pulpit).
#[tauri::command]
fn export_json(app: AppHandle, name: String, contents: String) -> Result<String, String> {
    let safe: String = name.chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.' { c } else { '_' })
        .collect();
    let safe = if safe.ends_with(".json") { safe } else { format!("{safe}.json") };
    let dir = app.path().desktop_dir()
        .or_else(|_| app.path().document_dir())
        .map_err(|e| e.to_string())?;
    let path = dir.join(safe);
    std::fs::write(&path, contents.as_bytes()).map_err(|e| e.to_string())?;
    Ok(path.to_string_lossy().to_string())
}

/// Pierwsze uruchomienie: wlacz "Uruchamiaj z Windows". Kolejne: odswiez sciezke do exe (gdyby plik przeniesiono).
fn first_run_autostart(app: &AppHandle) -> bool {
    let marker = app.path().app_data_dir().ok().map(|d| d.join("pierwsze_uruchomienie.txt"));
    let first = marker.as_ref().map(|m| !m.exists()).unwrap_or(false);
    if first {
        win::set_autostart(true);
        if let Some(m) = marker {
            if let Some(p) = m.parent() { let _ = std::fs::create_dir_all(p); }
            let _ = std::fs::write(m, "ok");
        }
    } else if win::autostart_enabled() {
        win::set_autostart(true);
    }
    win::autostart_enabled()
}

fn main() {
    let launched_by_windows = std::env::args().any(|a| a == "--autostart");
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
            // ponowne uruchomienie: nie tworzymy drugiego zasobnika, tylko pokazujemy ten
            if !argv.iter().any(|a| a == "--autostart") { user_show(app); }
        }))
        .manage(AppState {
            mode: Mutex::new(Mode::Expanded),
            shown: AtomicBool::new(false),
            follow_grok: AtomicBool::new(true),
            autostart: AtomicBool::new(false),
            grok_seen: AtomicBool::new(false),
            pill_pos: Mutex::new(None),
            drag: Mutex::new(None),
            watcher: Mutex::new(Watcher::new(WState::Hidden, 15_000, 3_000)),
            started: Instant::now(),
        })
        .on_window_event(|window, event| {
            // w trybie "z Windows" zamkniecie okna (np. Alt+F4) tylko chowa je do zasobnika
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                let app = window.app_handle();
                if app.state::<AppState>().autostart.load(Ordering::SeqCst) {
                    api.prevent_close();
                    user_hide(app);
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            collapse, expand, hide, get_mode, quit, get_settings, set_follow_grok, set_autostart, export_json, pill_press, pill_drag, pill_release
        ])
        .setup(move |app| {
            let show_i = MenuItem::with_id(app, "show", "Pokaz", true, None::<&str>)?;
            let hide_i = MenuItem::with_id(app, "hide", "Ukryj", true, None::<&str>)?;
            let pill_i = MenuItem::with_id(app, "pill", "Zwin do rogu", true, None::<&str>)?;
            let reset_i = MenuItem::with_id(app, "reset_pill", "Zwitek do rogu", true, None::<&str>)?;
            let log_i = MenuItem::with_id(app, "log", "Pokaz dziennik", true, None::<&str>)?;
            let quit_i = MenuItem::with_id(app, "quit", "Zakoncz", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&show_i, &hide_i, &pill_i, &reset_i, &log_i, &quit_i])?;
            let mut tb = TrayIconBuilder::with_id("zasobnik")
                .tooltip("Zasobnik na prompty")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, ev| match ev.id().as_ref() {
                    "show" => user_show(app),
                    "hide" => user_hide(app),
                    "pill" => { user_show(app); apply_mode(app, Mode::Pill); }
                    "reset_pill" => reset_pill_pos(app),
                    "log" => win::open_log(),
                    "quit" => app.exit(0),
                    _ => {}
                })
                .on_tray_icon_event(|tray, ev| {
                    if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = ev {
                        user_show(tray.app_handle());
                    }
                });
            if let Some(icon) = app.default_window_icon() { tb = tb.icon(icon.clone()); }
            tb.build(app)?;

            let handle = app.handle().clone();
            let saved = load_pill_pos(&handle);
            *handle.state::<AppState>().pill_pos.lock().unwrap() = saved;
            let auto = first_run_autostart(&handle);
            handle.state::<AppState>().autostart.store(auto, Ordering::SeqCst);
            if !launched_by_windows {
                user_show(&handle);
            }

            std::thread::spawn(move || {
                let mut exit_watch = GrokWatch::new(now_ms(&handle), 60_000, 15_000);
                let mut last_present: Option<bool> = None;
                win::log_line(&format!("--- start Zasobnik {} ({})", env!("CARGO_PKG_VERSION"),
                    if launched_by_windows { "uruchomiony z Windows" } else { "uruchomiony recznie" }));
                loop {
                    std::thread::sleep(Duration::from_millis(2000));
                    let now = now_ms(&handle);
                    let scan = win::scan_grok();
                    let present = scan.present;
                    if last_present != Some(present) {
                        let st0 = handle.state::<AppState>();
                        let mode = st0.watcher.lock().unwrap().state;
                        win::log_line(&format!("Grok {}: autostart={} razem_z_grokiem={} stan={:?} widzet_widoczny={}",
                            if present { "OTWARTY" } else { "ZAMKNIETY" },
                            st0.autostart.load(Ordering::SeqCst), st0.follow_grok.load(Ordering::SeqCst),
                            mode, st0.shown.load(Ordering::SeqCst)));
                        if scan.lines.is_empty() { win::log_line("  (brak okien z tytulem Groka)"); }
                        for l in &scan.lines { win::log_line(&format!("  {}", l)); }
                        last_present = Some(present);
                    }
                    let st = handle.state::<AppState>();
                    st.grok_seen.store(present, Ordering::SeqCst);
                    let follow = st.follow_grok.load(Ordering::SeqCst);
                    let watcher_mode = st.autostart.load(Ordering::SeqCst) || launched_by_windows;
                    if watcher_mode {
                        // tryb "z Windows": pokaz przy Groku, schowaj do zasobnika po jego zamknieciu
                        exit_watch = GrokWatch::new(now, 60_000, 15_000);
                        let act = st.watcher.lock().unwrap().tick(now, present, follow);
                        let h2 = handle.clone();
                        match act {
                            WAction::Show => { win::log_line("  -> pokazuje widzet"); let _ = handle.run_on_main_thread(move || apply_mode(&h2, Mode::Expanded)); }
                            WAction::Hide => { win::log_line("  -> chowam widzet do zasobnika (Grok zamkniety od 15 s)"); let _ = handle.run_on_main_thread(move || hide_widget(&h2)); }
                            WAction::Nothing => {}
                        }
                    } else {
                        // tryb reczny: zakoncz razem z Grokiem
                        st.watcher.lock().unwrap().tick(now, present, follow);
                        if exit_watch.tick(now, present, follow) == Action::Quit {
                            win::log_line("  -> koncze program (Grok zamkniety)");
                            handle.exit(0);
                            break;
                        }
                    }
                    let h3 = handle.clone();
                    let _ = handle.run_on_main_thread(move || keep_visible(&h3));
                }
            });
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("blad uruchomienia zasobnika");
}
