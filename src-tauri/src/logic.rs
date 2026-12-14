//! Czysta logika (bez Windows API) - testowana zwyklym "rustc --test".

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rect { pub x: i32, pub y: i32, pub w: i32, pub h: i32 }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode { Expanded, Pill }

impl Mode {
    pub fn as_str(&self) -> &'static str {
        match self { Mode::Expanded => "expanded", Mode::Pill => "pill" }
    }
}

/// Pelny widzet: 1/4 szerokosci obszaru roboczego (ale nie wezej niz 380 px logicznych),
/// cala wysokosc, przyklejony do prawej krawedzi.
pub fn layout_expanded(work: Rect, scale: f64) -> Rect {
    let min_w = (380.0 * scale).round() as i32;
    let mut w = work.w / 4;
    if w < min_w { w = min_w; }
    if w > work.w { w = work.w; }
    Rect { x: work.x + work.w - w, y: work.y, w, h: work.h }
}

/// Zwitek: 3/4 dawnej wielkosci (dawniej 176x88), czyli 132x66 logicznych pikseli, proporcja 2:1.
pub fn pill_size(scale: f64) -> (i32, i32) {
    ((132.0 * scale).round() as i32, (66.0 * scale).round() as i32)
}

/// Domyslnie: prawy GORNY rog obszaru roboczego (nie zaslania przyciskow na dole Imagine).
pub fn layout_pill(work: Rect, scale: f64) -> Rect {
    let (w, h) = pill_size(scale);
    let m = (10.0 * scale).round() as i32;
    Rect { x: work.x + work.w - w - m, y: work.y + m, w, h }
}

/// Czy punkt lezy w prostokacie.
pub fn contains(r: Rect, x: i32, y: i32) -> bool {
    x >= r.x && x < r.x + r.w && y >= r.y && y < r.y + r.h
}

/// Przesun zwitek tak, zeby caly miescil sie w obszarze roboczym.
pub fn clamp_pill(x: i32, y: i32, w: i32, h: i32, work: Rect) -> (i32, i32) {
    let max_x = (work.x + work.w - w).max(work.x);
    let max_y = (work.y + work.h - h).max(work.y);
    (x.clamp(work.x, max_x), y.clamp(work.y, max_y))
}

/// Zapisana pozycja zwitka: musi lezec na ktoryms ekranie (srodek zwitka), inaczej None = domyslny rog.
/// "works" to obszary robocze wszystkich monitorow.
pub fn place_saved_pill(saved: (i32, i32), w: i32, h: i32, screens: &[Rect], works: &[Rect]) -> Option<(i32, i32)> {
    let (cx, cy) = (saved.0 + w / 2, saved.1 + h / 2);
    let idx = screens.iter().position(|s| contains(*s, cx, cy))?;
    let work = works.get(idx).copied().or_else(|| works.first().copied())?;
    Some(clamp_pill(saved.0, saved.1, w, h, work))
}

/// Prog przeciagniecia: ruch mniejszy niz ~5 px logicznych to klikniecie.
pub fn is_drag(dx: i32, dy: i32, scale: f64) -> bool {
    let t = (5.0 * scale).round().max(3.0) as i32;
    dx.abs() >= t || dy.abs() >= t
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action { Stay, Quit }

/// Pilnuje, czy Grok jest otwarty. Gdy Groka nie bylo od startu - czeka "grace" ms.
/// Gdy Grok byl i zniknal - zamyka po "absence" ms.
pub struct GrokWatch {
    grace_ms: u64,
    absence_ms: u64,
    grace_start: u64,
    last_seen: Option<u64>,
}

impl GrokWatch {
    pub fn new(start_ms: u64, grace_ms: u64, absence_ms: u64) -> Self {
        GrokWatch { grace_ms, absence_ms, grace_start: start_ms, last_seen: None }
    }

    pub fn tick(&mut self, now: u64, grok_present: bool, follow_grok: bool) -> Action {
        if !follow_grok {
            // wylaczone: zaczynamy liczyc od nowa po ponownym wlaczeniu
            self.grace_start = now;
            if self.last_seen.is_some() { self.last_seen = Some(now); }
            return Action::Stay;
        }
        if grok_present {
            self.last_seen = Some(now);
            return Action::Stay;
        }
        match self.last_seen {
            Some(t) if now.saturating_sub(t) >= self.absence_ms => Action::Quit,
            Some(_) => Action::Stay,
            None if now.saturating_sub(self.grace_start) >= self.grace_ms => Action::Quit,
            None => Action::Stay,
        }
    }
}

/// Czy tytul okna wyglada na Groka (bez rozrozniania wielkosci liter).
pub fn is_grok_title(title: &str) -> bool {
    let t = title.trim().to_lowercase();
    t.ends_with("grok") || t.contains(" - grok") || t.contains("grok.com")
}

/// Dane jednego okna, zebrane przez Windows API (albo test).
#[derive(Clone, Debug, Default)]
pub struct WinInfo {
    pub title: String,
    pub class: String,
    pub exe: String,
    pub visible: bool,
    pub cloaked: bool,
    pub minimized: bool,
    pub tool_window: bool,
    pub app_window: bool,
    pub has_owner: bool,
    pub has_caption: bool,
    pub rect: Rect,
}

pub fn is_browser_window(class: &str, exe: &str) -> bool {
    let c = class.to_lowercase();
    let e = exe.to_lowercase();
    let e = e.rsplit(['\\', '/']).next().unwrap_or("").to_string();
    c.starts_with("chrome_widgetwin") || c == "mozillawindowclass" || c == "applicationframewindow"
        || matches!(e.as_str(), "chrome.exe" | "msedge.exe" | "firefox.exe" | "brave.exe" | "opera.exe" | "vivaldi.exe" | "grok.exe")
}

/// Czy prostokat przecina ktorys z ekranow.
fn on_any_screen(r: Rect, screens: &[Rect]) -> bool {
    screens.iter().any(|s| r.x < s.x + s.w && r.x + r.w > s.x && r.y < s.y + s.h && r.y + r.h > s.y)
}

/// Czy to prawdziwe, widoczne okno aplikacji Grok (a nie ukryte/zasloniete okno w tle).
/// Zwraca None gdy pasuje, albo powod odrzucenia (do dziennika).
pub fn grok_reject_reason(w: &WinInfo, screens: &[Rect]) -> Option<&'static str> {
    if !is_grok_title(&w.title) { return Some("tytul"); }
    if !w.visible { return Some("niewidoczne"); }
    if w.cloaked { return Some("zasloniete (cloaked)"); }
    if w.has_owner { return Some("okno podrzedne"); }
    if w.tool_window && !w.app_window { return Some("okno narzedziowe"); }
    if !(w.has_caption || w.app_window) { return Some("bez paska tytulu"); }
    if !is_browser_window(&w.class, &w.exe) { return Some("nie przegladarka"); }
    if !w.minimized {
        if w.rect.w <= 0 || w.rect.h <= 0 { return Some("zerowy rozmiar"); }
        if !screens.is_empty() && !on_any_screen(w.rect, screens) { return Some("poza ekranem"); }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    const FHD: Rect = Rect { x: 0, y: 0, w: 1920, h: 1040 };

    #[test] fn expanded_quarter_fhd() {
        assert_eq!(layout_expanded(FHD, 1.0), Rect { x: 1440, y: 0, w: 480, h: 1040 });
    }
    #[test] fn expanded_min_width_on_small_or_scaled() {
        let r = layout_expanded(Rect { x: 0, y: 0, w: 1366, h: 728 }, 1.0);
        assert_eq!(r.w, 380); assert_eq!(r.x + r.w, 1366);
        let r = layout_expanded(FHD, 1.5);
        assert_eq!(r.w, 570); assert_eq!(r.x, 1350);
    }
    #[test] fn expanded_4k_and_second_monitor() {
        let r = layout_expanded(Rect { x: 1920, y: 0, w: 3840, h: 2100 }, 2.0);
        assert_eq!(r, Rect { x: 1920 + 3840 - 960, y: 0, w: 960, h: 2100 });
    }
    #[test] fn expanded_never_wider_than_screen() {
        let r = layout_expanded(Rect { x: 0, y: 0, w: 300, h: 500 }, 1.0);
        assert_eq!(r.w, 300); assert_eq!(r.x, 0);
    }
    #[test] fn pill_top_right_three_quarters() {
        let r = layout_pill(FHD, 1.0);
        assert_eq!(r, Rect { x: 1920 - 132 - 10, y: 10, w: 132, h: 66 });
        assert_eq!(r.w, r.h * 2);
        assert_eq!(pill_size(1.0), (132, 66)); // 3/4 z 176x88
        let r = layout_pill(Rect { x: -1280, y: 100, w: 1280, h: 984 }, 1.25);
        assert_eq!(r.x + r.w + 13, 0); assert_eq!(r.y, 100 + 13);
        assert_eq!((r.w, r.h), (165, 83));
    }
    #[test] fn pill_clamp_and_saved_position() {
        let screens = [Rect { x: 0, y: 0, w: 1920, h: 1080 }, Rect { x: -1920, y: 0, w: 1920, h: 1080 }];
        let works = [FHD, Rect { x: -1920, y: 0, w: 1920, h: 1040 }];
        assert_eq!(place_saved_pill((500, 300), 132, 66, &screens, &works), Some((500, 300)));
        assert_eq!(place_saved_pill((-1500, 200), 132, 66, &screens, &works), Some((-1500, 200)));
        // czesciowo poza ekranem -> dosuniete do obszaru roboczego
        assert_eq!(place_saved_pill((1850, 1020), 132, 66, &screens, &works), Some((1920 - 132, 1040 - 66)));
        // poza wszystkimi ekranami -> brak (domyslny prawy gorny rog)
        assert_eq!(place_saved_pill((4000, 300), 132, 66, &screens, &works), None);
        assert_eq!(place_saved_pill((-100, -500), 132, 66, &screens, &works), None);
    }
    #[test] fn drag_threshold() {
        assert!(!is_drag(2, 2, 1.0));
        assert!(!is_drag(4, 0, 1.0));
        assert!(is_drag(5, 0, 1.0));
        assert!(is_drag(0, -6, 1.0));
        assert!(!is_drag(6, 0, 1.5));
        assert!(is_drag(8, 0, 1.5));
    }
    #[test] fn watch_quits_after_grok_closed() {
        let mut g = GrokWatch::new(0, 60_000, 15_000);
        assert_eq!(g.tick(2_000, true, true), Action::Stay);
        assert_eq!(g.tick(4_000, false, true), Action::Stay);
        assert_eq!(g.tick(16_000, false, true), Action::Stay);
        assert_eq!(g.tick(17_000, false, true), Action::Quit);
    }
    #[test] fn watch_short_gap_is_ok() {
        let mut g = GrokWatch::new(0, 60_000, 15_000);
        g.tick(2_000, true, true);
        assert_eq!(g.tick(12_000, false, true), Action::Stay);
        assert_eq!(g.tick(14_000, true, true), Action::Stay);
        assert_eq!(g.tick(28_000, false, true), Action::Stay);
    }
    #[test] fn watch_grace_without_grok() {
        let mut g = GrokWatch::new(0, 60_000, 15_000);
        assert_eq!(g.tick(58_000, false, true), Action::Stay);
        assert_eq!(g.tick(60_000, false, true), Action::Quit);
    }
    #[test] fn watch_disabled_never_quits_and_resets() {
        let mut g = GrokWatch::new(0, 60_000, 15_000);
        assert_eq!(g.tick(500_000, false, false), Action::Stay);
        assert_eq!(g.tick(502_000, false, true), Action::Stay);
        assert_eq!(g.tick(560_000, false, true), Action::Quit);
        let mut g = GrokWatch::new(0, 60_000, 15_000);
        g.tick(1_000, true, true);
        g.tick(100_000, false, false);
        assert_eq!(g.tick(110_000, false, true), Action::Stay);
        assert_eq!(g.tick(115_000, false, true), Action::Quit);
    }
    #[test] fn grok_titles() {
        assert!(is_grok_title("Grok"));
        assert!(is_grok_title("Grok - Zbychu - Grok"));
        assert!(is_grok_title("Imagine - grok.com - Google Chrome"));
        assert!(is_grok_title("  grok  "));
        assert!(!is_grok_title("Grok - Google Chrome"));
        assert!(!is_grok_title("Grokipedia - Wikipedia"));
        assert!(!is_grok_title("grok-folder - Eksplorator plikow"));
        assert!(!is_grok_title("Zasobnik na prompty"));
        assert!(!is_grok_title("YouTube - Google Chrome"));
    }
}

/// Tryb "z Windows": program siedzi w zasobniku systemowym i sam pokazuje/chowa widzet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WState { Hidden, HiddenByUser, Shown, Pinned }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WAction { Nothing, Show, Hide }

/// Pokazywanie jest "na zboczu": widzet wyskakuje, gdy Grok przechodzi z "zamkniety" na "otwarty".
/// Grok liczy sie jako zamkniety po "close_ms" nieobecnosci (ok. 3 s). Chowamy po "absence_ms" (ok. 15 s).
pub struct Watcher {
    pub state: WState,
    absence_ms: u64,
    close_ms: u64,
    last_seen: Option<u64>,
    grok_open: bool,
}

impl Watcher {
    pub fn new(state: WState, absence_ms: u64, close_ms: u64) -> Self {
        Watcher { state, absence_ms, close_ms, last_seen: None, grok_open: false }
    }
    /// Uzytkownik kliknal "Pokaz" (albo uruchomil program recznie): widoczny, dopoki Grok sie nie pojawi i nie zniknie.
    pub fn user_show(&mut self) { if self.state != WState::Shown { self.state = WState::Pinned; } }
    /// Uzytkownik kliknal "Ukryj": nie pokazuj ponownie, dopoki Grok nie zostanie zamkniety i otwarty na nowo.
    pub fn user_hide(&mut self) { self.state = WState::HiddenByUser; }

    pub fn tick(&mut self, now: u64, grok_present: bool, follow_grok: bool) -> WAction {
        let mut opened = false;
        if grok_present {
            self.last_seen = Some(now);
            if !self.grok_open { self.grok_open = true; opened = true; }
        } else if self.grok_open {
            let gone = self.last_seen.map(|t| now.saturating_sub(t)).unwrap_or(u64::MAX);
            if gone >= self.close_ms {
                self.grok_open = false;
            }
        }
        if !follow_grok {
            if self.state == WState::Shown { self.last_seen = Some(now); }
            return WAction::Nothing;
        }
        match self.state {
            WState::Hidden => {
                if opened { self.state = WState::Shown; WAction::Show } else { WAction::Nothing }
            }
            WState::HiddenByUser => {
                // ukryty recznie: pokaz dopiero, gdy Grok zostanie otwarty na nowo
                if opened { self.state = WState::Shown; WAction::Show } else { WAction::Nothing }
            }
            WState::Pinned => {
                if grok_present { self.state = WState::Shown; }
                WAction::Nothing
            }
            WState::Shown => {
                let gone = self.last_seen.map(|t| now.saturating_sub(t)).unwrap_or(0);
                if !grok_present && gone >= self.absence_ms {
                    self.state = WState::Hidden; WAction::Hide
                } else { WAction::Nothing }
            }
        }
    }
}

#[cfg(test)]
mod watcher_tests {
    use super::*;
    fn w() -> Watcher { Watcher::new(WState::Hidden, 15_000, 3_000) }

    #[test] fn shows_when_grok_opens_and_hides_after_15s() {
        let mut w = w();
        assert_eq!(w.tick(2_000, false, true), WAction::Nothing);
        assert_eq!(w.tick(4_000, true, true), WAction::Show);
        assert_eq!(w.tick(6_000, true, true), WAction::Nothing);
        assert_eq!(w.tick(8_000, false, true), WAction::Nothing);
        assert_eq!(w.tick(20_000, false, true), WAction::Nothing);
        assert_eq!(w.tick(21_000, false, true), WAction::Hide);
        assert_eq!(w.tick(40_000, false, true), WAction::Nothing);
        assert_eq!(w.tick(42_000, true, true), WAction::Show);
    }
    #[test] fn user_hide_respected_while_same_grok_open() {
        let mut w = w();
        w.tick(2_000, true, true);
        w.user_hide();
        assert_eq!(w.tick(4_000, true, true), WAction::Nothing);
        assert_eq!(w.tick(6_000, false, true), WAction::Nothing); // 2 s - jeszcze nie zamkniecie
        assert_eq!(w.tick(6_500, true, true), WAction::Nothing);
        assert_eq!(w.state, WState::HiddenByUser);
    }
    #[test] fn user_hide_then_short_close_then_reopen_shows() {
        let mut w = w();
        w.tick(2_000, true, true);
        w.user_hide();
        assert_eq!(w.tick(4_000, false, true), WAction::Nothing);
        assert_eq!(w.tick(7_000, false, true), WAction::Nothing); // 3 s -> Grok zamkniety
        assert_eq!(w.tick(8_000, true, true), WAction::Show);
    }
    #[test] fn hidden_by_user_without_grok_shows_on_next_open() {
        let mut w = w();
        w.user_show();
        w.user_hide();
        assert_eq!(w.tick(10_000, false, true), WAction::Nothing);
        assert_eq!(w.tick(20_000, true, true), WAction::Show);
    }
    #[test] fn flicker_under_3s_is_not_reopen() {
        let mut w = w();
        assert_eq!(w.tick(2_000, true, true), WAction::Show);
        w.tick(4_000, false, true);
        assert_eq!(w.tick(5_000, true, true), WAction::Nothing);
        assert_eq!(w.state, WState::Shown);
    }
    #[test] fn manual_show_without_grok_stays() {
        let mut w = w();
        w.user_show();
        assert_eq!(w.tick(100_000, false, true), WAction::Nothing);
        assert_eq!(w.state, WState::Pinned);
        assert_eq!(w.tick(102_000, true, true), WAction::Nothing);
        assert_eq!(w.state, WState::Shown);
        assert_eq!(w.tick(118_000, false, true), WAction::Hide);
    }
    #[test] fn follow_off_never_hides_or_shows() {
        let mut w = w();
        assert_eq!(w.tick(2_000, true, false), WAction::Nothing);
        w.user_show(); w.tick(3_000, true, true);
        assert_eq!(w.tick(90_000, false, false), WAction::Nothing);
        assert_eq!(w.tick(92_000, false, true), WAction::Nothing);
        assert_eq!(w.tick(107_000, false, true), WAction::Hide);
    }
    #[test] fn startup_with_grok_already_open_shows() {
        let mut w = w();
        assert_eq!(w.tick(2_000, true, true), WAction::Show);
    }
}

#[cfg(test)]
mod window_tests {
    use super::*;
    const SCREENS: [Rect; 1] = [Rect { x: 0, y: 0, w: 1920, h: 1080 }];
    fn grok() -> WinInfo {
        WinInfo { title: "Grok - Zbychu - Grok".into(), class: "Chrome_WidgetWin_1".into(), exe: "C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe".into(),
            visible: true, has_caption: true, rect: Rect { x: 100, y: 100, w: 1200, h: 800 }, ..Default::default() }
    }
    #[test] fn real_grok_app_window_counts() { assert_eq!(grok_reject_reason(&grok(), &SCREENS), None); }
    #[test] fn minimized_grok_counts() {
        let mut g = grok(); g.minimized = true; g.rect = Rect { x: -32000, y: -32000, w: 160, h: 28 };
        assert_eq!(grok_reject_reason(&g, &SCREENS), None);
    }
    #[test] fn cloaked_background_window_ignored() {
        let mut g = grok(); g.cloaked = true;
        assert!(grok_reject_reason(&g, &SCREENS).is_some());
    }
    #[test] fn tool_owned_zero_offscreen_ignored() {
        let mut g = grok(); g.tool_window = true; assert!(grok_reject_reason(&g, &SCREENS).is_some());
        let mut g = grok(); g.has_owner = true; assert!(grok_reject_reason(&g, &SCREENS).is_some());
        let mut g = grok(); g.rect.w = 0; assert!(grok_reject_reason(&g, &SCREENS).is_some());
        let mut g = grok(); g.rect = Rect { x: 5000, y: 5000, w: 300, h: 200 }; assert!(grok_reject_reason(&g, &SCREENS).is_some());
        let mut g = grok(); g.visible = false; assert!(grok_reject_reason(&g, &SCREENS).is_some());
    }
    #[test] fn non_browser_ignored_but_firefox_ok() {
        let mut g = grok(); g.class = "Notepad".into(); g.exe = "notepad.exe".into();
        assert!(grok_reject_reason(&g, &SCREENS).is_some());
        let mut g = grok(); g.class = "MozillaWindowClass".into(); g.exe = "firefox.exe".into();
        assert_eq!(grok_reject_reason(&g, &SCREENS), None);
        let mut g = grok(); g.title = "grok.com - Mozilla Firefox".into(); g.class = "MozillaWindowClass".into();
        assert_eq!(grok_reject_reason(&g, &SCREENS), None);
    }
    #[test] fn second_monitor_left_of_primary() {
        let screens = [Rect { x: 0, y: 0, w: 1920, h: 1080 }, Rect { x: -1920, y: 0, w: 1920, h: 1080 }];
        let mut g = grok(); g.rect = Rect { x: -1800, y: 50, w: 1000, h: 700 };
        assert_eq!(grok_reject_reason(&g, &screens), None);
    }
}
