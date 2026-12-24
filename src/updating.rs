//! Update checks of the installed copy: a background check every 10 minutes and a click on the
//! version in Settings both only look for a newer release of this fork and announce it. Nothing
//! is ever downloaded or installed by the app; clicking an announced update opens the fork's
//! releases page in the browser, and the user downloads and installs it themselves.

use accountswitcher::{install, profile, update};
use windows::core::HSTRING;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{SetTimer, SW_SHOWNORMAL};

use crate::panel::{Updates, View};
use crate::{deliver, flyout, with, App, Done};

/// Looks for a new release (main window timer).
const T_UPDATE: usize = 5;

/// What an update check found.
pub enum Found {
    /// Nothing newer.
    Nothing,
    /// A newer release exists; it is announced, never installed by the app.
    Available(update::Version),
}

/// Whether this copy checks for updates: the installed copy of a release build.
pub fn offered() -> bool {
    install::enabled() && install::is_installed()
}

/// How often the installed copy looks for a new release (milliseconds). Test profiles look every
/// second.
fn check_every() -> u32 {
    if profile::name().is_some() {
        1000
    } else {
        update::CHECK_EVERY.as_millis() as u32
    }
}

/// Opens this fork's releases page in the browser. Only ever called from the user's own click
/// on an announced update. A test profile never opens a browser.
fn open_releases_page() {
    if profile::name().is_some() {
        return;
    }
    let page = HSTRING::from(update::releases_page());
    let verb = HSTRING::from("open");
    unsafe {
        ShellExecuteW(None, &verb, &page, None, None, SW_SHOWNORMAL);
    }
}

/// Looks for a newer release on a worker thread. `asked`: the user clicked the version in
/// Settings. When an update is already announced, that click opens the releases page instead of
/// checking again. Either way the check only reads which release is the latest; it downloads
/// and installs nothing, however the release is marked upstream.
pub fn start(app: &mut App, asked: bool) {
    if app.ui.updates == Updates::Off {
        return;
    }
    if asked && matches!(app.ui.updates, Updates::Available(_)) {
        open_releases_page();
        return;
    }
    if app.updating {
        return;
    }
    if asked {
        app.update_asked = true;
        app.ui.updates = Updates::Checking;
        app.ui.error = None;
        flyout::refresh(app);
    }
    app.updating = true;
    let main = app.main.0 as usize;
    std::thread::spawn(move || {
        let result = (|| {
            let latest = update::latest_version()?.filter(|v| *v > update::Version::current());
            Ok(match latest {
                Some(v) => Found::Available(v),
                None => Found::Nothing,
            })
        })();
        deliver(main, Done::Update(result));
    });
}

pub fn on_done(app: &mut App, result: Result<Found, String>) {
    app.updating = false;
    let asked = std::mem::take(&mut app.update_asked);
    match result {
        Ok(Found::Available(v)) => app.ui.updates = Updates::Available(v),
        Ok(Found::Nothing) => {
            app.ui.updates = if asked { Updates::UpToDate } else { Updates::Idle };
        }
        // A failed background check (offline, GitHub busy) is simply tried again next time; an
        // announced update stays announced.
        Err(e) => {
            if asked {
                if !matches!(app.ui.updates, Updates::Available(_)) {
                    app.ui.updates = Updates::Idle;
                }
                if flyout::open(app) && app.ui.view == View::Settings {
                    app.ui.error = Some(e);
                }
            }
        }
    }
    flyout::refresh(app);
}

/// Starts the background checks; the first waits a little, so starting with Windows isn't slowed
/// by it.
pub fn schedule(main: HWND) {
    let first = if profile::name().is_some() { 1000 } else { 30_000 };
    unsafe { SetTimer(Some(main), T_UPDATE, first, None) };
}

/// Handles the main window's update timer.
pub fn on_timer(hwnd: HWND, id: usize) {
    if id == T_UPDATE {
        unsafe { SetTimer(Some(hwnd), T_UPDATE, check_every(), None) };
        with(|a| start(a, false));
    }
}
