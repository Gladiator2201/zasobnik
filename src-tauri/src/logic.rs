//! Czysta logika (bez Windows API) - testowana zwyklym "rustc --test".

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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

/// Zwitek: podwojna srednia ikona (2:1) w prawym dolnym rogu obszaru roboczego.
pub fn layout_pill(work: Rect, scale: f64) -> Rect {
    let w = (176.0 * scale).round() as i32;
    let h = (88.0 * scale).round() as i32;
    let m = (10.0 * scale).round() as i32;
    Rect { x: work.x + work.w - w - m, y: work.y + work.h - h - m, w, h }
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
    title.to_lowercase().contains("grok")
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
    #[test] fn pill_bottom_right() {
        let r = layout_pill(FHD, 1.0);
        assert_eq!(r, Rect { x: 1920 - 176 - 10, y: 1040 - 88 - 10, w: 176, h: 88 });
        assert_eq!(r.w, r.h * 2);
        let r = layout_pill(Rect { x: -1280, y: 100, w: 1280, h: 984 }, 1.25);
        assert_eq!(r.x + r.w + 13, 0); assert_eq!(r.y + r.h + 13, 1084);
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
        assert!(is_grok_title("Grok - Google Chrome"));
        assert!(is_grok_title("Imagine - grok.com - Google Chrome"));
        assert!(!is_grok_title("Zasobnik na prompty"));
        assert!(!is_grok_title("YouTube - Google Chrome"));
    }
}

/// Tryb "z Windows": program siedzi w zasobniku systemowym i sam pokazuje/chowa widzet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WState { Hidden, HiddenByUser, Shown, Pinned }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WAction { Nothing, Show, Hide }

pub struct Watcher { pub state: WState, last_seen: u64, absence_ms: u64 }

impl Watcher {
    pub fn new(state: WState, absence_ms: u64) -> Self { Watcher { state, last_seen: 0, absence_ms } }
    /// Uzytkownik kliknal "Pokaz" (albo uruchomil program recznie): widoczny, dopoki Grok sie nie pojawi i nie zniknie.
    pub fn user_show(&mut self) { if self.state != WState::Shown { self.state = WState::Pinned; } }
    /// Uzytkownik kliknal "Ukryj": nie pokazuj ponownie, dopoki ten Grok jest otwarty.
    pub fn user_hide(&mut self) { self.state = WState::HiddenByUser; }

    pub fn tick(&mut self, now: u64, grok_present: bool, follow_grok: bool) -> WAction {
        if grok_present { self.last_seen = now; }
        match self.state {
            WState::Hidden => {
                if grok_present && follow_grok { self.state = WState::Shown; WAction::Show } else { WAction::Nothing }
            }
            WState::HiddenByUser => {
                if !grok_present { self.state = WState::Hidden; }
                WAction::Nothing
            }
            WState::Pinned => {
                if grok_present { self.state = WState::Shown; }
                WAction::Nothing
            }
            WState::Shown => {
                if !follow_grok { self.last_seen = now; return WAction::Nothing; }
                if !grok_present && now.saturating_sub(self.last_seen) >= self.absence_ms {
                    self.state = WState::Hidden; WAction::Hide
                } else { WAction::Nothing }
            }
        }
    }
}

#[cfg(test)]
mod watcher_tests {
    use super::*;
    #[test] fn shows_when_grok_opens_and_hides_after_15s() {
        let mut w = Watcher::new(WState::Hidden, 15_000);
        assert_eq!(w.tick(2_000, false, true), WAction::Nothing);
        assert_eq!(w.tick(4_000, true, true), WAction::Show);
        assert_eq!(w.tick(6_000, true, true), WAction::Nothing);
        assert_eq!(w.tick(8_000, false, true), WAction::Nothing);
        assert_eq!(w.tick(20_000, false, true), WAction::Nothing);
        assert_eq!(w.tick(21_000, false, true), WAction::Hide);
        assert_eq!(w.tick(40_000, false, true), WAction::Nothing);
        assert_eq!(w.tick(42_000, true, true), WAction::Show);
    }
    #[test] fn user_hide_is_respected_until_grok_closes() {
        let mut w = Watcher::new(WState::Hidden, 15_000);
        w.tick(2_000, true, true);
        w.user_hide();
        assert_eq!(w.tick(4_000, true, true), WAction::Nothing);
        assert_eq!(w.tick(6_000, false, true), WAction::Nothing);
        assert_eq!(w.tick(8_000, true, true), WAction::Show);
    }
    #[test] fn manual_show_without_grok_stays() {
        let mut w = Watcher::new(WState::Hidden, 15_000);
        w.user_show();
        assert_eq!(w.tick(100_000, false, true), WAction::Nothing);
        assert_eq!(w.state, WState::Pinned);
        assert_eq!(w.tick(102_000, true, true), WAction::Nothing);
        assert_eq!(w.state, WState::Shown);
        assert_eq!(w.tick(118_000, false, true), WAction::Hide);
    }
    #[test] fn follow_off_never_hides_or_shows() {
        let mut w = Watcher::new(WState::Hidden, 15_000);
        assert_eq!(w.tick(2_000, true, false), WAction::Nothing);
        w.user_show(); w.tick(3_000, true, true);
        assert_eq!(w.tick(90_000, false, false), WAction::Nothing);
        assert_eq!(w.tick(92_000, false, true), WAction::Nothing);
        assert_eq!(w.tick(107_000, false, true), WAction::Hide);
    }
}
