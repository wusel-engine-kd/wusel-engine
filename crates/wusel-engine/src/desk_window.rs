// SPDX-License-Identifier: GPL-3.0-or-later

//! The window among everything else on the desk: which screen it is on, whether the pointer may
//! leave it during a match, and what becomes of the match while another window has the keyboard.
//! All of that only where the player wants it (options `screen`, `keep_pointer`, `pause_away`).
//! On X11 it also sees to it that clicks with Alt reach the match.

use crate::session::Session;
use crate::{Running, hold, home, input, options};
use std::sync::{PoisonError, RwLock};
use std::time::{Duration, Instant};
use winit::dpi::{PhysicalPosition, PhysicalSize};
use winit::monitor::MonitorHandle;
use winit::window::{Fullscreen, Window};

/// Sizes of the screens there are, for the settings.
static SCREENS: RwLock<Vec<(u32, u32)>> = RwLock::new(Vec::new());

/// Windows lets a pointer go when anything happens to a window: it is asked again after so long.
const AGAIN: Duration = Duration::from_secs(1);

/// What was done about the window last.
#[derive(Default)]
pub struct Desk {
    /// The pointer is kept in the window. When the system was asked for that.
    kept: bool,
    asked: Option<Instant>,
    /// The match was paused because somebody went to another window.
    paused: bool,
    /// Another window had the keyboard.
    away: bool,
}

/// The screens from left to right, those above each other from top to bottom: as their numbers count.
pub fn screens(all: impl Iterator<Item = MonitorHandle>) -> Vec<MonitorHandle> {
    let mut all: Vec<_> = all.filter(|m| m.size().width > 0).collect();
    all.sort_by_key(|m| (m.position().x, m.position().y));
    let sizes = all.iter().map(|m| (m.size().width, m.size().height)).collect();
    *SCREENS.write().unwrap_or_else(PoisonError::into_inner) = sizes;
    all
}

/// Their sizes when somebody looked last.
pub fn sizes() -> Vec<(u32, u32)> {
    SCREENS.read().unwrap_or_else(PoisonError::into_inner).clone()
}

/// The one the player has chosen, if it is connected; `None`: wherever the system puts the window.
pub fn chosen(all: &[MonitorHandle]) -> Option<MonitorHandle> {
    let n = usize::try_from(options::value("screen")).ok()?;
    all.get(n.checked_sub(1)?).cloned()
}

/// Fullscreen, on the chosen screen or on that where the window is.
pub fn whole(window: &Window) -> Fullscreen {
    Fullscreen::Borderless(chosen(&screens(window.available_monitors())))
}

/// Where a window of this size is in the middle of a screen.
pub fn middle(screen: &MonitorHandle, own: PhysicalSize<u32>) -> PhysicalPosition<i32> {
    let (at, all) = (screen.position(), screen.size());
    let half = |all: u32, own: u32| (all as i32 - own as i32).max(0) / 2;
    PhysicalPosition::new(at.x + half(all.width, own.width), at.y + half(all.height, own.height))
}

/// Another screen was chosen.
pub fn change_screen(window: &Window) {
    if window.fullscreen().is_some() {
        return window.set_fullscreen(Some(whole(window)));
    }
    let Some(screen) = chosen(&screens(window.available_monitors())) else { return };
    let large = window.is_maximized();
    if large {
        window.set_maximized(false);
    }
    window.set_outer_position(middle(&screen, window.outer_size()));
    if large {
        window.set_maximized(true);
    }
}

/// Once per round of the program.
pub(crate) fn look(r: &mut Running) {
    keep_pointer(r);
    if std::mem::replace(&mut r.desk.away, !r.focused) == r.focused {
        pause(r, !r.focused);
    }
}

/// Whether the pointer has to stay in the window: a match goes on, and nothing lies over it.
fn is_kept(r: &Running) -> bool {
    let goes_on = r.table.as_ref().map(|t| !t.paused()).or(r.scene.as_ref().map(|s| !s.paused()));
    goes_on == Some(true)
        && r.focused
        && r.mode.mode() == input::InputMode::KeyboardMouse
        && options::on("keep_pointer")
        && !home::over::is_open(r)
}

/// Alt is held in a match of Settlers IV, where a click with it sends soldiers away without fighting, or
/// takes all of a kind. Many desktops on X11 move or resize the window with it instead (i3, Xfce), and the
/// match hears nothing. They get no clicks as long as a program has the pointer.
fn wants_alt(r: &Running) -> bool {
    r.alt && r.focused && r.scene.is_some() && !home::over::is_open(r) && is_x11(&r.window)
}

fn is_x11(window: &Window) -> bool {
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    window.window_handle().is_ok_and(|h| matches!(h.as_raw(), RawWindowHandle::Xlib(_) | RawWindowHandle::Xcb(_)))
}

fn keep_pointer(r: &mut Running) {
    // (while the map is dragged the pointer is held anyway, and let go afterwards)
    if r.hold.from().is_some() {
        r.desk.asked = None;
        return;
    }
    let keep = is_kept(r) || wants_alt(r);
    if !keep && !r.desk.kept || keep && r.desk.kept && r.desk.asked.is_some_and(|t| t.elapsed() < AGAIN) {
        return;
    }
    hold::keep(&r.window, keep);
    (r.desk.kept, r.desk.asked) = (keep, keep.then(Instant::now));
}

/// Somebody went to another window, or came back. Only a match without others stands still, and only
/// one that somebody plays; whoever had paused it finds it paused.
fn pause(r: &mut Running, away: bool) {
    if away && !options::on("pause_away") || !away && !std::mem::take(&mut r.desk.paused) {
        return;
    }
    let own = |s: &Session| matches!(s, Session::Local { .. });
    if let Some(t) = r.table.as_mut().filter(|t| own(&t.session) && t.paused() != away) {
        t.pause(away);
        r.desk.paused = away;
    } else if let Some(s) = r.scene.as_mut().filter(|s| own(&s.session) && s.net.local_paused != away) {
        s.net.local_paused = away;
        r.desk.paused = away;
    }
}
