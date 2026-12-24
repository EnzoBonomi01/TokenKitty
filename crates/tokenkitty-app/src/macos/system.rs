//! What the app asks macOS for outside its own windows: screens, the Dock, other apps and login.
use crate::collectors::{app_data_dir, user_home_dir};
use crate::pet::ScreenRect;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSAlert, NSAlertStyle, NSApplication, NSModalResponseOK, NSOpenPanel, NSScreen, NSWindow,
    NSWorkspace,
};
use objc2_core_foundation::{CFRetained, CGRect};
use objc2_core_graphics::{CGWindowListCopyWindowInfo, CGWindowListOption, kCGNullWindowID};
use objc2_foundation::{NSArray, NSDictionary, NSNumber, NSRect, NSString, NSURL, ns_string};
use std::fs;
use std::io;
use std::path::PathBuf;
use tokenkitty_core::behavior::RectI;

const LABEL: &str = "io.github.enzobonomi01.tokenkitty";

/// The screen with the menu bar. AppKit measures everything up from its bottom-left corner, and
/// the rest of the app down from its top-left one.
pub fn main_screen_height(mtm: MainThreadMarker) -> f64 {
    NSScreen::screens(mtm)
        .firstObject()
        .map_or(0.0, |s| s.frame().size.height)
}

fn from_top(r: NSRect, screen_height: f64) -> RectI {
    let bottom = screen_height - r.origin.y;
    RectI {
        left: r.origin.x.round() as i32,
        top: (bottom - r.size.height).round() as i32,
        right: (r.origin.x + r.size.width).round() as i32,
        bottom: bottom.round() as i32,
    }
}

/// Where the cat can stand and where its windows fit, on the screen with the menu bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Desk {
    /// The screen without the menu bar, down to its bottom edge.
    pub floor: RectI,
    /// The screen without the menu bar and the Dock.
    pub work: RectI,
    pub dock: Option<RectI>,
}

/// Stands in for the screen while there is none, as when every monitor is unplugged.
pub const NO_SCREEN: Desk = {
    let floor = RectI {
        left: 0,
        top: 0,
        right: 1280,
        bottom: 800,
    };
    Desk {
        floor,
        work: floor,
        dock: None,
    }
};

pub fn desk(mtm: MainThreadMarker) -> Option<Desk> {
    let screen = NSScreen::screens(mtm).firstObject()?;
    let height = screen.frame().size.height;
    let frame = from_top(screen.frame(), height);
    let work = from_top(screen.visibleFrame(), height);
    let floor = RectI {
        bottom: frame.bottom,
        ..work
    };
    let strip = RectI {
        top: work.bottom,
        ..floor
    };
    Some(Desk {
        floor,
        work,
        dock: dock(strip, dock_rect()),
    })
}

/// The Dock's own rectangle inside the `strip` that macOS reserves at the bottom of the screen.
fn dock(strip: RectI, asked: Option<RectI>) -> Option<RectI> {
    // A hidden Dock, or one on the side of the screen, reserves (almost) nothing here.
    if strip.height() < 16 {
        return None;
    }
    let fits = |r: &RectI| {
        (r.top - strip.top).abs() <= 24
            && r.width() > r.height()
            && r.left >= strip.left - 2
            && r.right <= strip.right + 2
    };
    Some(asked.filter(fits).unwrap_or(strip))
}

/// Asks the Dock where it is. The call is private but has existed since early macOS versions, needs
/// no permission, and the caller does without it when it is gone or answers nonsense.
fn dock_rect() -> Option<RectI> {
    type CoreDockGetRect = unsafe extern "C" fn(*mut CGRect);
    // SAFETY: looks a symbol up by name in the libraries that are already loaded.
    let symbol = unsafe { libc::dlsym(libc::RTLD_DEFAULT, c"CoreDockGetRect".as_ptr()) };
    if symbol.is_null() {
        return None;
    }
    let mut r = CGRect::ZERO;
    // SAFETY: the function takes a pointer to the rectangle that it fills in.
    unsafe { std::mem::transmute::<*mut libc::c_void, CoreDockGetRect>(symbol)(&mut r) };
    Some(RectI {
        left: r.origin.x.round() as i32,
        top: r.origin.y.round() as i32,
        right: (r.origin.x + r.size.width).round() as i32,
        bottom: (r.origin.y + r.size.height).round() as i32,
    })
}

/// Another app fills a whole screen: in its own full screen space, which `cat` does not join, or
/// with a borderless window over the desktop, as some games do.
pub fn fullscreen_app(cat: &NSWindow) -> bool {
    !cat.isOnActiveSpace() || front_app_covers_a_screen(cat.mtm()).unwrap_or(false)
}

fn front_app_covers_a_screen(mtm: MainThreadMarker) -> Option<bool> {
    let front = NSWorkspace::sharedWorkspace().frontmostApplication()?;
    let pid = front.processIdentifier();
    let height = main_screen_height(mtm);
    let screens: Vec<_> = NSScreen::screens(mtm)
        .iter()
        .map(|s| from_top(s.frame(), height))
        .collect();
    let windows = CGWindowListCopyWindowInfo(
        CGWindowListOption::OptionOnScreenOnly | CGWindowListOption::ExcludeDesktopElements,
        kCGNullWindowID,
    )?;
    // SAFETY: CFArray and NSArray are the same object, and this list holds one dictionary with
    // string keys for each window.
    let windows: &NSArray<NSDictionary<NSString, AnyObject>> =
        unsafe { CFRetained::as_ptr(&windows).cast().as_ref() };
    Some(windows.iter().any(|w| {
        let number = |d: &NSDictionary<NSString, AnyObject>, key: &str| {
            let value = d.objectForKey(&NSString::from_str(key))?;
            Some(value.downcast_ref::<NSNumber>()?.as_f64())
        };
        let bounds = || {
            let bounds = w.objectForKey(ns_string!("kCGWindowBounds"))?;
            // SAFETY: the bounds are a dictionary with string keys, as written by macOS.
            let bounds: &NSDictionary<NSString, AnyObject> =
                unsafe { &*std::ptr::from_ref(bounds.downcast_ref::<NSDictionary>()?).cast() };
            let (x, y) = (number(bounds, "X")?, number(bounds, "Y")?);
            Some(ScreenRect {
                left: x.round() as i32,
                top: y.round() as i32,
                right: (x + number(bounds, "Width")?).round() as i32,
                bottom: (y + number(bounds, "Height")?).round() as i32,
            })
        };
        number(&w, "kCGWindowOwnerPID") == Some(pid.into())
            && number(&w, "kCGWindowLayer") == Some(0.0)
            && bounds().is_some_and(|b| {
                screens.iter().any(|s| {
                    b.covers(ScreenRect {
                        left: s.left,
                        top: s.top,
                        right: s.right,
                        bottom: s.bottom,
                    })
                })
            })
    }))
}

/// `true` when another copy of the app is open. Otherwise this one holds the lock until it ends.
pub fn already_running() -> bool {
    let dir = app_data_dir();
    let _ = fs::create_dir_all(&dir);
    let Ok(lock) = fs::File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join("instance.lock"))
    else {
        return false;
    };
    let taken = matches!(lock.try_lock(), Err(fs::TryLockError::WouldBlock));
    std::mem::forget(lock);
    taken
}

fn login_agent_path() -> Option<PathBuf> {
    Some(user_home_dir()?.join(format!("Library/LaunchAgents/{LABEL}.plist")))
}

/// Opens the app at login, or stops doing it, from the next login on.
pub fn open_at_login(on: bool) -> Result<(), String> {
    let path = login_agent_path().ok_or("Pasta do usuário não encontrada.")?;
    if !on {
        return match fs::remove_file(&path) {
            Err(err) if err.kind() != io::ErrorKind::NotFound => Err(err.to_string()),
            _ => Ok(()),
        };
    }
    let exe = std::env::current_exe().map_err(|err| err.to_string())?;
    let exe = exe.to_string_lossy();
    // macOS runs a freshly downloaded app from a temporary copy until it is moved.
    if exe.contains("/AppTranslocation/") {
        return Err(
            "Mova o TokenKitty para a pasta Aplicativos, abra de novo e tente outra vez.".into(),
        );
    }
    let plist = login_agent(&exe);
    if fs::read_to_string(&path).is_ok_and(|old| old == plist) {
        return Ok(());
    }
    path.parent()
        .map_or(Ok(()), fs::create_dir_all)
        .and_then(|()| fs::write(&path, plist))
        .map_err(|err| err.to_string())
}

fn login_agent(exe: &str) -> String {
    let exe = exe
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>Label</key>
	<string>{LABEL}</string>
	<key>AssociatedBundleIdentifiers</key>
	<string>{LABEL}</string>
	<key>ProgramArguments</key>
	<array>
		<string>{exe}</string>
	</array>
	<key>LimitLoadToSessionType</key>
	<string>Aqua</string>
	<key>ProcessType</key>
	<string>Interactive</string>
	<key>RunAtLoad</key>
	<true/>
</dict>
</plist>
"#
    )
}

pub fn open_url(url: &str) {
    if let Some(url) = NSURL::URLWithString(&NSString::from_str(url)) {
        NSWorkspace::sharedWorkspace().openURL(&url);
    }
}

/// Brings the app's normal windows to the front, which an app without a Dock icon has to ask for.
pub fn activate(mtm: MainThreadMarker) {
    #[allow(deprecated)] // The replacement only exists since macOS 14.
    NSApplication::sharedApplication(mtm).activateIgnoringOtherApps(true);
}

pub fn warn(mtm: MainThreadMarker, title: &str, text: &str) {
    activate(mtm);
    let alert = NSAlert::new(mtm);
    alert.setAlertStyle(NSAlertStyle::Warning);
    alert.setMessageText(&NSString::from_str(title));
    alert.setInformativeText(&NSString::from_str(text));
    alert.runModal();
}

pub fn pick_json_file(mtm: MainThreadMarker, message: &str) -> Option<PathBuf> {
    activate(mtm);
    let panel: Retained<NSOpenPanel> = NSOpenPanel::openPanel(mtm);
    panel.setMessage(Some(&NSString::from_str(message)));
    #[allow(deprecated)] // The replacement needs one more framework just to say "json".
    panel.setAllowedFileTypes(Some(&NSArray::from_slice(&[ns_string!("json")])));
    if panel.runModal() != NSModalResponseOK {
        return None;
    }
    Some(PathBuf::from(panel.URL()?.path()?.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const STRIP: RectI = RectI {
        left: 0,
        top: 706,
        right: 1024,
        bottom: 768,
    };

    #[test]
    fn dock_uses_the_real_rectangle_only_when_it_makes_sense() {
        let real = RectI {
            left: 37,
            right: 987,
            ..STRIP
        };
        assert_eq!(dock(STRIP, Some(real)), Some(real));
        assert_eq!(dock(STRIP, None), Some(STRIP));
        let on_the_side = RectI {
            left: 0,
            top: 100,
            right: 62,
            bottom: 700,
        };
        assert_eq!(dock(STRIP, Some(on_the_side)), Some(STRIP));
        let hidden = RectI { top: 764, ..STRIP };
        assert_eq!(dock(hidden, Some(real)), None);
    }

    #[test]
    fn login_agent_is_a_valid_plist_for_any_path() {
        let exe = "/Applications/Eu & Você <3/TokenKitty.app/Contents/MacOS/tokenkitty";
        let file =
            std::env::temp_dir().join(format!("tokenkitty-agent-{}.plist", std::process::id()));
        fs::write(&file, login_agent(exe)).unwrap();
        let read = std::process::Command::new("/usr/bin/plutil")
            .args(["-extract", "ProgramArguments.0", "raw", "-o", "-"])
            .arg(&file)
            .output()
            .unwrap();
        fs::remove_file(file).unwrap();
        assert_eq!(String::from_utf8(read.stdout).unwrap().trim_end(), exe);
    }
}
