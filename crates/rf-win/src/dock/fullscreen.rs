//! "Is a full-screen application in front?", so the islands can get out of the way of a game or a video and come back after it.
//!
//! The decision is pure ([`is_fullscreen`]): the window in front covers the whole monitor, is not the desktop or a shell window, is
//! not one of ours, and is not an ordinary maximised window. A maximised window covers the whole monitor too when the Windows
//! taskbar hides itself; it keeps its title bar, or (a frameless Electron or Qt window) its sizing frame together with the maximised
//! state. A game or a full-screen video has neither. Exceptions that keep `WS_CAPTION` bits in `GWL_STYLE` while presenting full
//! screen: a UWP frame window fitting the monitor exactly, and a borderless `WS_POPUP` window without a sizing frame (`WS_THICKFRAME`,
//! e.g. SDL / Source 2 games in borderless full-screen mode).

use super::layout::Rect;

/// What the decision needs to know about the window in front.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Foreground {
    pub rect: Rect,
    /// The desktop, the taskbar, the Start menu or another piece of the shell.
    pub shell: bool,
    /// A window of this process (the islands themselves, the app's own windows).
    pub own: bool,
    /// Has both the border and the dialog-frame style bits that make a title bar (`WS_CAPTION`).
    pub caption: bool,
    /// Is maximised (`WS_MAXIMIZE`) and has a sizing frame (`WS_THICKFRAME`): an ordinary maximised window, however it paints its
    /// own title bar.
    pub maximized_frame: bool,
    /// A `WS_POPUP` window without a sizing frame (`WS_THICKFRAME`): games in borderless full-screen mode (such as SDL / Source 2)
    /// may keep `WS_CAPTION` bits in `GWL_STYLE` while covering the monitor as a borderless popup.
    pub borderless_popup: bool,
    /// An `ApplicationFrameWindow`: the frame every UWP app lives in.
    pub uwp_frame: bool,
    /// A screen-capture program's overlay ([`is_capture_overlay`]).
    pub capture: bool,
}

/// The programs whose screenshot overlay covers the monitor for a moment and takes the foreground (Win+Shift+S, Print Screen):
/// Windows 11's Snipping Tool, the older screen clipping host and Snip & Sketch. Windows' taskbar and its open flyouts stay as they
/// are under that overlay, and so a screenshot is expected to show the dock as it is: hiding it for "a full-screen app" took it out
/// of every screenshot. Matched by the program's file name (the overlay's class, `XamlWindow`, is any WinUI 3 app's). Print Screen
/// may belong to another program than Windows' own: Photoshop Express (`PSExpressCore.exe`, whose "ScreenshotWindow" is a
/// borderless topmost window on every monitor, seen on a user's PC where Print Screen closed the open panel), and the capture tools
/// people bind to it in its place.
pub const CAPTURE_EXES: [&str; 8] = [
    "SnippingTool.exe",
    "ScreenClippingHost.exe",
    "ScreenSketch.exe",
    "PSExpressCore.exe",
    "ShareX.exe",
    "Greenshot.exe",
    "Lightshot.exe",
    "flameshot.exe",
];

/// Whether `path` (a program's path or file name) is one of [`CAPTURE_EXES`].
pub fn is_capture_exe(path: &str) -> bool {
    let name = path.rsplit(['\\', '/']).next().unwrap_or(path);
    CAPTURE_EXES.iter().any(|e| e.eq_ignore_ascii_case(name))
}

/// Whether window `hwnd` belongs to a screen-capture program. The answer for the last window asked is kept (the dock asks every
/// half second and the panels more often; the overlay is one window while it is up), so the program is looked up once per window.
pub fn is_capture_window(hwnd: isize) -> bool {
    use std::sync::Mutex;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId;
    static LAST: Mutex<Option<(isize, u32, bool)>> = Mutex::new(None);
    if hwnd == 0 {
        return false;
    }
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(HWND(hwnd as *mut _), Some(&mut pid)) };
    if pid == 0 {
        return false;
    }
    let mut last = LAST.lock().unwrap_or_else(|p| p.into_inner());
    if let Some((h, p, yes)) = *last
        && h == hwnd
        && p == pid
    {
        return yes;
    }
    // (a program that could not be asked is not remembered: the next ask tries again)
    let Some(exe) = crate::tasklist::exe_of(pid) else { return false };
    let yes = is_capture_exe(&exe.to_string_lossy());
    *last = Some((hwnd, pid, yes));
    yes
}

/// Whether `hwnd` is a screen-capture program's OVERLAY: one of its windows that is topmost and covers its whole monitor. The program's
/// own editor window (Snipping Tool's, Photoshop Express's) is an ordinary window, maximised or not, and a dock panel must close when a
/// click goes to it like to any other. (Not "no title bar": Snipping Tool's WinUI overlay keeps the caption bits, `0x00C00000`.)
pub fn is_capture_overlay(hwnd: isize) -> bool {
    use windows::Win32::Foundation::{HWND, RECT};
    use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow};
    use windows::Win32::UI::WindowsAndMessaging::{GWL_EXSTYLE, GetWindowLongPtrW, GetWindowRect, WS_EX_TOPMOST};
    if !is_capture_window(hwnd) {
        return false;
    }
    let h = HWND(hwnd as *mut _);
    let mut r = RECT::default();
    let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
    // SAFETY: plain reads of a window's and its monitor's rectangles; a window that went meanwhile fails and is no overlay.
    unsafe {
        if GetWindowLongPtrW(h, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 == 0 {
            return false;
        }
        if GetWindowRect(h, &mut r).is_err() || !GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut mi).as_bool() {
            return false;
        }
    }
    let m = mi.rcMonitor;
    Rect::new(r.left, r.top, r.right, r.bottom).covers(&Rect::new(m.left, m.top, m.right, m.bottom))
}

/// The frame window of every UWP app.
pub const UWP_FRAME_CLASS: &str = "ApplicationFrameWindow";

/// Window classes of the shell: they may cover the whole screen without being a full-screen application.
pub const SHELL_CLASSES: [&str; 8] = [
    "Progman",
    "WorkerW",
    "Shell_TrayWnd",
    "Shell_SecondaryTrayWnd",
    "Windows.UI.Core.CoreWindow",
    "XamlExplorerHostIslandWindow",
    "MultitaskingViewFrame",
    "TaskListThumbnailWnd",
];

/// Whether `class` (a window class name) belongs to the shell.
pub fn is_shell_class(class: &str) -> bool {
    SHELL_CLASSES.iter().any(|c| c.eq_ignore_ascii_case(class))
}

/// The decision: `fg` is the window in front (`None`: nothing is, or it could not be read), `monitor` the primary monitor's whole
/// rectangle (not its work area).
pub fn is_fullscreen(fg: Option<&Foreground>, monitor: Rect) -> bool {
    let Some(fg) = fg else { return false };
    if fg.shell || fg.own || fg.capture || fg.maximized_frame {
        return false;
    }
    if monitor.width() <= 0 || monitor.height() <= 0 || !fg.rect.covers(&monitor) {
        return false;
    }
    // a title bar means an ordinary window that happens to reach the edges - except a UWP app's frame fitting the monitor exactly,
    // or a borderless WS_POPUP without a sizing frame (e.g. SDL / Source 2 games keeping WS_CAPTION in borderless full-screen mode)
    !fg.caption || (fg.uwp_frame && fg.rect == monitor) || fg.borderless_popup
}

/// `WS_CAPTION` is `WS_BORDER | WS_DLGFRAME`: both bits make a title bar.
pub const WS_CAPTION_BITS: u32 = 0x00C0_0000;

pub fn has_caption(style: u32) -> bool {
    style & WS_CAPTION_BITS == WS_CAPTION_BITS
}

const WS_POPUP: u32 = 0x8000_0000;
const WS_MAXIMIZE: u32 = 0x0100_0000;
const WS_THICKFRAME: u32 = 0x0004_0000;

/// A maximised window with a sizing frame (see [`Foreground::maximized_frame`]).
pub fn has_maximized_frame(style: u32) -> bool {
    style & (WS_MAXIMIZE | WS_THICKFRAME) == (WS_MAXIMIZE | WS_THICKFRAME)
}

/// A `WS_POPUP` window without a sizing frame (`WS_THICKFRAME`) (see [`Foreground::borderless_popup`]).
pub fn is_borderless_popup(style: u32) -> bool {
    (style & WS_POPUP) != 0 && (style & WS_THICKFRAME) == 0
}

/// Reads the window in front. `None` when there is none or it cannot be measured.
pub fn foreground() -> Option<Foreground> {
    use windows::Win32::Foundation::RECT;
    use windows::Win32::System::Threading::GetCurrentProcessId;
    use windows::Win32::UI::WindowsAndMessaging::{GWL_STYLE, GetClassNameW, GetForegroundWindow, GetWindowLongPtrW, GetWindowRect, GetWindowThreadProcessId};
    unsafe {
        let h = GetForegroundWindow();
        if h.0.is_null() {
            return None;
        }
        let mut r = RECT::default();
        GetWindowRect(h, &mut r).ok()?;
        let mut pid = 0u32;
        GetWindowThreadProcessId(h, Some(&mut pid));
        let mut class = [0u16; 128];
        let n = GetClassNameW(h, &mut class);
        let class = String::from_utf16_lossy(&class[..n.max(0) as usize]);
        let style = GetWindowLongPtrW(h, GWL_STYLE) as u32;
        Some(Foreground {
            rect: Rect::new(r.left, r.top, r.right, r.bottom),
            // (our own desktop's cover windows are the desktop: never a full-screen application, whichever process asks - the first
            // test knows this process's covers, the second reads the mark every cover of a build with this change carries, so that the
            // cover of ANOTHER host process of such a build is not taken for a game either. A cover of an older build carries no mark
            // and is not recognised; the cover pin, not this test, is what keeps a cover from ever reaching all four edges)
            shell: is_shell_class(&class) || crate::desktop::cover::is_cover(h.0 as isize) || crate::desktop::cover::is_marked_cover(h.0 as isize),
            own: pid == GetCurrentProcessId(),
            caption: has_caption(style),
            maximized_frame: has_maximized_frame(style),
            borderless_popup: is_borderless_popup(style),
            uwp_frame: class.eq_ignore_ascii_case(UWP_FRAME_CLASS),
            // (the overlay only: a capture program's own editor or viewer in full screen is a full-screen app like any other)
            capture: is_capture_overlay(h.0 as isize),
        })
    }
}

/// Whether a full-screen application is in front on the primary monitor right now. Cheap (a few window calls): fine to call every
/// half second or on every foreground change.
pub fn on_primary() -> bool {
    let Some(m) = super::system::primary_monitor() else { return false };
    is_fullscreen(foreground().as_ref(), m.rect)
}

#[cfg(test)]
mod tests {
    use super::*;

    const MON: Rect = Rect::new(0, 0, 1920, 1080);

    fn fg(rect: Rect) -> Foreground {
        Foreground {
            rect,
            shell: false,
            own: false,
            caption: false,
            maximized_frame: false,
            borderless_popup: false,
            uwp_frame: false,
            capture: false,
        }
    }

    #[test]
    fn a_screenshot_overlay_is_never_full_screen() {
        // (Snipping Tool's overlay: a borderless window over the whole monitor, in front while the user picks the area)
        assert!(!is_fullscreen(Some(&Foreground { capture: true, ..fg(MON) }), MON));
    }

    #[test]
    fn capture_programs_are_known_by_their_file_name() {
        assert!(is_capture_exe(r"C:\Program Files\WindowsApps\Microsoft.ScreenSketch_11.2609.15.0_x64__8wekyb3d8bbwe\SnippingTool\SnippingTool.exe"));
        assert!(is_capture_exe("snippingtool.EXE"));
        assert!(is_capture_exe(r"C:\Windows\SystemApps\x\ScreenClippingHost.exe"));
        assert!(!is_capture_exe(r"C:\Windows\notepad.exe"));
        assert!(!is_capture_exe("SnippingToolX.exe"));
        // (Print Screen bound to Photoshop Express)
        assert!(is_capture_exe(r"C:\Program Files\WindowsApps\AdobeSystemsIncorporated.AdobePhotoshopExpress_6.11.0.0_x64__mtcwf2zmmt10c\PSExpressCore.exe"));
        assert!(is_capture_exe("sharex.exe"));
        assert!(!is_capture_window(0));
    }

    #[test]
    fn a_game_covering_the_monitor_is_full_screen() {
        assert!(is_fullscreen(Some(&fg(MON)), MON));
        // a borderless window a few px bigger than the monitor
        assert!(is_fullscreen(Some(&fg(Rect::new(-1, -1, 1921, 1081))), MON));
    }

    #[test]
    fn an_ordinary_or_smaller_window_is_not() {
        assert!(!is_fullscreen(Some(&fg(Rect::new(0, 0, 1920, 1032))), MON), "a maximised window above the taskbar");
        assert!(!is_fullscreen(Some(&fg(Rect::new(100, 100, 900, 700))), MON));
        assert!(!is_fullscreen(Some(&fg(Rect::new(-32000, -32000, -31840, -31972))), MON), "a minimised window");
        assert!(!is_fullscreen(None, MON));
    }

    #[test]
    fn a_maximised_window_with_a_title_bar_is_not_even_without_a_taskbar() {
        // with the Windows taskbar on auto-hide a maximised window reaches the monitor's edges
        let max = Foreground { caption: true, ..fg(Rect::new(-8, -8, 1928, 1088)) };
        assert!(!is_fullscreen(Some(&max), MON));
    }

    #[test]
    fn a_frameless_maximised_window_is_not_full_screen_either() {
        // Electron / Qt windows without a title bar: maximised with a sizing frame, grown by the frame past the monitor
        let max = Foreground { maximized_frame: true, ..fg(Rect::new(-8, -8, 1928, 1088)) };
        assert!(!is_fullscreen(Some(&max), MON));
        // a game's borderless window has no sizing frame, whatever else it has
        assert!(is_fullscreen(Some(&fg(Rect::new(0, 0, 1920, 1080))), MON));
    }

    #[test]
    fn a_full_screen_uwp_app_keeps_its_title_bar_but_fits_the_monitor_exactly() {
        let uwp = |rect| Foreground { caption: true, uwp_frame: true, ..fg(rect) };
        assert!(is_fullscreen(Some(&uwp(MON)), MON));
        // maximised: a few px outside the monitor, not full screen
        assert!(!is_fullscreen(Some(&uwp(Rect::new(-8, -8, 1928, 1088))), MON));
        // an ordinary window with a title bar that fits the monitor exactly is still not
        assert!(!is_fullscreen(Some(&Foreground { caption: true, ..fg(MON) }), MON));
    }

    #[test]
    fn a_borderless_popup_game_keeping_caption_is_full_screen() {
        // e.g. Dota 2 / SDL_app borderless full-screen (style 0x96CA0000: WS_POPUP | WS_CAPTION, no WS_THICKFRAME)
        let style = 0x96CA_0000u32;
        assert!(has_caption(style));
        assert!(!has_maximized_frame(style));
        assert!(is_borderless_popup(style));
        assert!(!is_borderless_popup(style | WS_THICKFRAME), "a resizable popup with a sizing frame is not borderless");

        let game = |rect| Foreground { caption: true, borderless_popup: true, ..fg(rect) };
        assert!(is_fullscreen(Some(&game(MON)), MON));
        assert!(is_fullscreen(Some(&game(Rect::new(-1, -1, 1921, 1081))), MON));
        assert!(!is_fullscreen(Some(&game(Rect::new(100, 100, 900, 700))), MON), "a smaller popup dialog is not full screen");
    }

    #[test]
    fn the_desktop_the_shell_and_ourselves_are_never_full_screen() {
        assert!(!is_fullscreen(Some(&Foreground { shell: true, ..fg(MON) }), MON));
        assert!(!is_fullscreen(Some(&Foreground { own: true, ..fg(MON) }), MON));
    }

    #[test]
    fn only_the_primary_monitor_counts() {
        // a game on a second monitor to the right does not cover the primary one
        assert!(!is_fullscreen(Some(&fg(Rect::new(1920, 0, 3840, 1080))), MON));
        // a degenerate monitor never makes everything full screen
        assert!(!is_fullscreen(Some(&fg(MON)), Rect::new(0, 0, 0, 0)));
    }

    #[test]
    fn shell_classes_and_styles() {
        assert!(is_shell_class("Progman"));
        assert!(is_shell_class("workerw"));
        assert!(is_shell_class("Shell_TrayWnd"));
        assert!(!is_shell_class("Chrome_WidgetWin_1"));
        assert!(has_caption(0x00C0_0000 | 0x1000_0000));
        assert!(!has_caption(0x8000_0000)); // WS_POPUP alone
        assert!(!has_caption(0x0080_0000)); // WS_BORDER alone
        assert!(has_maximized_frame(0x0100_0000 | 0x0004_0000 | 0x1000_0000));
        assert!(!has_maximized_frame(0x0100_0000), "maximised without a sizing frame (a game)");
        assert!(!has_maximized_frame(0x0004_0000), "a sizing frame without being maximised");
    }

    /// Read-only: a window that is nobody's cover carries no mark (the real marked case needs a window, which no test here shows).
    #[test]
    fn an_ordinary_window_is_not_a_marked_cover() {
        use windows::Win32::UI::WindowsAndMessaging::GetDesktopWindow;
        assert!(!crate::desktop::cover::is_marked_cover(0));
        assert!(!crate::desktop::cover::is_marked_cover(unsafe { GetDesktopWindow() }.0 as isize));
    }

    /// Read-only: the live read of the window in front is self-consistent (a rectangle that is not inverted, or no window at all).
    #[test]
    fn the_live_read_is_sane() {
        if let Some(f) = foreground() {
            assert!(f.rect.right >= f.rect.left && f.rect.bottom >= f.rect.top, "{f:?}");
        }
        on_primary(); // must not panic or hang
    }
}
