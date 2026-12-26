//! The desktop popup window (KL-012). The runtime decides *what* is shown (`klauvie-app`'s
//! popup director); this module only gives that state a surface:
//!
//! * the window is created when a popup first shows and destroyed when none is left, so an idle
//!   Klauvie owns no extra window, no extra WebView and no timer;
//! * it is created without activation (`focused(false)`, `focusable(false)`), so the user's
//!   active application keeps the keyboard focus, and it has no taskbar button;
//! * it sits in the bottom-right corner of the work area (taskbar excluded) of the monitor the
//!   mouse pointer is on, sized for that monitor's scale factor.
//!
//! Only opening a popup marks its one notification read (done by the service); closing, timing
//! out and holding never mark or dismiss anything. No popup is created while the main window
//! is on screen.
//!
//! "Go to session" is the one moment the popup takes the focus: Windows lets another window come
//! forward only from the focused application, and the popup hands it on to VS Code at once.
//!
//! KL-014G: the window is transparent and larger than the panel, so Vie can stand to the panel's
//! left and above it (`VIE_LEFT`, `VIE_TOP`; `src/vie/popupPlan.ts` uses the same numbers). When a
//! popup ends, the page gets `popup://closing` and the window stops taking clicks; it is
//! destroyed `LEAVE_MS` later unless a new popup state arrived in the meantime.
//!
//! KL-014G.1: the transparent area must not take the clicks meant for the desktop or the app
//! below. Once Vie has arrived (the page says so, `popup_settled`), the window gets a native
//! shape (`region.rs`): the rounded panel and the corner Vie stands in. While she flies in, and
//! while she leaves (the window then ignores the pointer), the window keeps its whole area so her
//! path is never clipped.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

use klauvie_app::dto::PopupEvent;
use tauri::{
    AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindowBuilder,
    Wry, window::Color,
};

use crate::region::{self, Rect, Shape};
use crate::window;

/// Label of the popup window; `capabilities/popup.json` is bound to it.
pub const POPUP_WINDOW: &str = "popup";
/// The popup window's full state, `PopupView` JSON. Sent to an existing popup window only.
pub const POPUP_UPDATE_EVENT: &str = "popup://update";
/// Sent to the main window when the user opens a popup. The payload is the popup's id string.
pub const POPUP_OPEN_EVENT: &str = "popup://open";
/// Sent to the main window when a live notice (a session needs the user, a limit changed) arrives
/// while that window is open. The payload is `PopupView` JSON.
pub const LIVE_NOTICE_EVENT: &str = "notice://live";
/// Sent to the popup window just before it closes, so Vie can leave. No payload.
pub const POPUP_CLOSING_EVENT: &str = "popup://closing";

/// Panel size in logical pixels; the physical size follows the monitor's scale factor.
const PANEL_WIDTH: f64 = 372.0;
const PANEL_HEIGHT: f64 = 124.0;
/// Transparent room for Vie left of and above the panel, in logical pixels.
const VIE_LEFT: f64 = 184.0;
const VIE_TOP: f64 = 28.0;
/// Window size: the panel plus Vie's room.
const WIDTH: f64 = PANEL_WIDTH + VIE_LEFT;
const HEIGHT: f64 = PANEL_HEIGHT + VIE_TOP;
/// Gap between the panel and the work area's edges, in logical pixels.
const MARGIN: f64 = 16.0;
/// Fully transparent: the page draws the panel and Vie; nothing else shows.
const BACKGROUND: Color = Color(0, 0, 0, 0);
/// Time Vie gets to leave before the window is destroyed.
const LEAVE_MS: u64 = 800;
/// The panel's corner radius (`.pop` in popup.css), in logical pixels.
const PANEL_RADIUS: f64 = 8.0;
/// Where Vie may draw once she has arrived, in logical pixels: from here to the panel's left edge
/// and the window's bottom. Measured on the A02, A04 and R01 holds (x 22 to 183, y 14 to 151) and
/// the picture shown with 3D off (x 24 to 172, y 4 to 152), with a little room.
const VIE_AREA_LEFT: f64 = 12.0;
const VIE_AREA_TOP: f64 = 4.0;

/// Counts popup states. A delayed close goes ahead only if no state came after it, so a popup
/// that shows again while the old one is leaving is never closed by mistake.
static GENERATION: AtomicU64 = AtomicU64::new(0);
/// The page reported that Vie has arrived: the window may take its compact shape.
static SETTLED: AtomicBool = AtomicBool::new(false);
/// The window is leaving: it ignores the pointer and keeps its whole area for Vie's exit.
static LEAVING: AtomicBool = AtomicBool::new(false);

/// An integer rectangle in physical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Placement {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

/// Bottom-right placement inside `work` (x, y, width, height of the monitor's work area in
/// physical pixels). Never larger than the work area and never outside it. A scale factor that
/// is not a positive finite number is treated as 1.
pub fn placement(work: Placement, scale: f64) -> Placement {
    let scale = if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    };
    let margin = (MARGIN * scale).round() as u32;
    let width = ((WIDTH * scale).round() as u32).min(work.width.saturating_sub(margin));
    let height = ((HEIGHT * scale).round() as u32).min(work.height.saturating_sub(margin));
    let right = i64::from(work.x) + i64::from(work.width);
    let bottom = i64::from(work.y) + i64::from(work.height);
    let x = (right - i64::from(width) - i64::from(margin)).max(i64::from(work.x));
    let y = (bottom - i64::from(height) - i64::from(margin)).max(i64::from(work.y));
    Placement {
        x: x as i32,
        y: y as i32,
        width,
        height,
    }
}

/// The window's compact shape for a window of `width` × `height` physical pixels: the panel
/// (rounded, like `.pop`) and Vie's corner left of it. The panel's box follows popup.css: from
/// (`VIE_LEFT`, `VIE_TOP`) to the window's right and bottom edges. A scale factor that is not a
/// positive finite number is treated as 1.
pub fn settled_shape(width: u32, height: u32, scale: f64) -> Shape {
    let scale = if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    };
    let w = i32::try_from(width).unwrap_or(i32::MAX);
    let h = i32::try_from(height).unwrap_or(i32::MAX);
    let px = |logical: f64, limit: i32| ((logical * scale).round() as i32).clamp(0, limit);
    let panel = Rect {
        left: px(VIE_LEFT, w),
        top: px(VIE_TOP, h),
        right: w,
        bottom: h,
    };
    Shape {
        rounded: panel,
        radius: px(PANEL_RADIUS, w.min(h) / 2),
        plain: Rect {
            left: px(VIE_AREA_LEFT, panel.left),
            top: px(VIE_AREA_TOP, h),
            right: panel.left,
            bottom: h,
        },
    }
}

/// The page tells where Vie is: arrived (`true`) or flying in (`false`). Changes the window's
/// shape only; no popup state.
pub fn settle(app: &AppHandle<Wry>, settled: bool) {
    SETTLED.store(settled, Ordering::SeqCst);
    let handle = app.clone();
    if let Err(error) = app.run_on_main_thread(move || {
        if let Some(window) = handle.get_webview_window(POPUP_WINDOW) {
            reshape(&window);
        }
    }) {
        eprintln!("Klauvie could not reach its popup window thread: {error}");
    }
}

/// Gives the window the shape that fits now: compact once Vie has arrived, whole otherwise. A
/// failure is logged and leaves the whole area: the panel then still works, only the empty
/// corner keeps taking clicks.
fn reshape(window: &tauri::WebviewWindow<Wry>) {
    let compact = SETTLED.load(Ordering::SeqCst) && !LEAVING.load(Ordering::SeqCst);
    let shape = if compact {
        match (window.inner_size(), window.scale_factor()) {
            (Ok(size), Ok(scale)) => Some(settled_shape(size.width, size.height, scale)),
            _ => None,
        }
    } else {
        None
    };
    if let Err(error) = region::apply(window, shape) {
        eprintln!("Klauvie could not shape its popup: {error}");
    }
}

/// Called right before VS Code is brought forward for a session the user asked for. Without the
/// focus Windows would only let VS Code blink in the taskbar.
pub fn take_focus(app: &AppHandle<Wry>) {
    if let Some(window) = app.get_webview_window(POPUP_WINDOW)
        && window.set_focus().is_ok()
    {
        // `set_focus` only sends a message. An answer from the same thread means it was handled.
        let _ = window.is_focused();
    }
}

/// Applies one popup state: shows or updates the window, or destroys it. Called from the
/// runtime's thread; the window work itself runs on the main thread, in order.
pub fn apply(app: &AppHandle<Wry>, event: PopupEvent) {
    if let PopupEvent::InApp(notice) = &event {
        // Not a popup state: it must not cancel the close of a popup that is leaving.
        if let Err(error) = app.emit_to(window::MAIN_WINDOW, LIVE_NOTICE_EVENT, notice) {
            eprintln!("Klauvie could not tell its window about a notice: {error}");
        }
        return;
    }
    let generation = GENERATION.fetch_add(1, Ordering::SeqCst) + 1;
    let handle = app.clone();
    if let Err(error) = app.run_on_main_thread(move || {
        if let Err(error) = apply_now(&handle, event, generation) {
            eprintln!("Klauvie could not update its popup: {error}");
        }
    }) {
        eprintln!("Klauvie could not reach its popup window thread: {error}");
    }
}

fn apply_now(app: &AppHandle<Wry>, event: PopupEvent, generation: u64) -> tauri::Result<()> {
    let existing = app.get_webview_window(POPUP_WINDOW);
    match event {
        PopupEvent::Hide => match existing {
            Some(window) => leave(app, &window, generation),
            None => Ok(()),
        },
        // The main window is on screen: the app shows the notification, not a popup. A popup
        // that is still around goes too.
        PopupEvent::Show(_) if window::main_on_screen(app) => match existing {
            Some(window) => close(&window),
            None => Ok(()),
        },
        PopupEvent::Show(view) => match existing {
            Some(window) => {
                // It may be leaving: it takes clicks again, and the newer generation cancels
                // the pending close.
                window.set_ignore_cursor_events(false)?;
                if LEAVING.swap(false, Ordering::SeqCst) {
                    reshape(&window);
                }
                if !window.is_visible().unwrap_or(true) {
                    window.show()?;
                }
                window.emit(POPUP_UPDATE_EVENT, &view)
            }
            // A new window reads the state itself (`popup_current`) once its page is ready.
            None => create(app),
        },
        PopupEvent::InApp(_) => Ok(()),
    }
}

/// Lets Vie leave, then ends the window: the page hears `popup://closing`, the window stops
/// taking clicks, and `LEAVE_MS` later it is destroyed unless a newer popup state arrived. A
/// hidden window, or one the page cannot be told about, is closed at once.
fn leave(
    app: &AppHandle<Wry>,
    window: &tauri::WebviewWindow<Wry>,
    generation: u64,
) -> tauri::Result<()> {
    if !window.is_visible().unwrap_or(false) || window.set_ignore_cursor_events(true).is_err() {
        return close(window);
    }
    // Vie's exit may cross the whole window; it no longer takes clicks anyway.
    LEAVING.store(true, Ordering::SeqCst);
    reshape(window);
    if window.emit(POPUP_CLOSING_EVENT, ()).is_err() {
        return close(window);
    }
    let handle = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(LEAVE_MS));
        let main = handle.clone();
        let queued = handle.run_on_main_thread(move || {
            if GENERATION.load(Ordering::SeqCst) != generation {
                return;
            }
            if let Some(window) = main.get_webview_window(POPUP_WINDOW)
                && let Err(error) = close(&window)
            {
                eprintln!("Klauvie could not close its popup: {error}");
            }
        });
        if let Err(error) = queued {
            eprintln!("Klauvie could not reach its popup window thread: {error}");
        }
    });
    Ok(())
}

/// Ends the popup window: out of sight at once, then destroyed. If destroying fails the window
/// is at least hidden and the next popup reuses it.
fn close(window: &tauri::WebviewWindow<Wry>) -> tauri::Result<()> {
    let hidden = window.hide();
    window.destroy().or(hidden)
}

/// The monitor under the mouse pointer, else the primary monitor. Reads the pointer position
/// only; nothing is moved or clicked.
fn target_monitor(app: &AppHandle<Wry>) -> tauri::Result<Option<tauri::Monitor>> {
    if let Ok(cursor) = app.cursor_position()
        && let Some(monitor) = app.monitor_from_point(cursor.x, cursor.y)?
    {
        return Ok(Some(monitor));
    }
    app.primary_monitor()
}

fn create(app: &AppHandle<Wry>) -> tauri::Result<()> {
    let target = target_monitor(app)?.map(|monitor| {
        let area = monitor.work_area();
        let scale = monitor.scale_factor();
        let placed = placement(
            Placement {
                x: area.position.x,
                y: area.position.y,
                width: area.size.width,
                height: area.size.height,
            },
            scale,
        );
        (placed, scale)
    });
    // A rough logical position is enough here; the exact physical one is set right after.
    let (x, y, width, height) = match &target {
        Some((placed, scale)) => (
            f64::from(placed.x) / scale,
            f64::from(placed.y) / scale,
            f64::from(placed.width) / scale,
            f64::from(placed.height) / scale,
        ),
        None => (MARGIN, MARGIN, WIDTH, HEIGHT),
    };
    // A new page: Vie has not arrived yet, so the window starts with its whole area.
    SETTLED.store(false, Ordering::SeqCst);
    LEAVING.store(false, Ordering::SeqCst);
    let window = WebviewWindowBuilder::new(app, POPUP_WINDOW, WebviewUrl::App("popup.html".into()))
        .title("Klauvie")
        .inner_size(width, height)
        .position(x, y)
        .decorations(false)
        .resizable(false)
        .maximizable(false)
        .minimizable(false)
        .skip_taskbar(true)
        .always_on_top(true)
        // Transparent around the panel; a system shadow would outline the whole window.
        .transparent(true)
        .shadow(false)
        .background_color(BACKGROUND)
        // Shown without activation and unable to take the focus: the active app keeps it.
        .focused(false)
        .focusable(false)
        .build()?;
    // Without this Windows paints an old title bar over Vie when the popup is clicked. A failure
    // costs only that: the popup still works.
    if let Err(error) = region::without_frame(&window) {
        eprintln!("Klauvie could not turn off its popup's frame: {error}");
    }
    if let Some((placed, _)) = target {
        window.set_size(PhysicalSize::new(placed.width, placed.height))?;
        window.set_position(PhysicalPosition::new(placed.x, placed.y))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const FULL_HD: Placement = Placement {
        x: 0,
        y: 0,
        width: 1920,
        height: 1040, // 1080 minus a 40 px taskbar
    };

    #[test]
    fn sits_in_the_bottom_right_corner_above_the_taskbar() {
        let placed = placement(FULL_HD, 1.0);
        // The panel (372 × 124) plus Vie's room (184 left, 28 above).
        assert_eq!((placed.width, placed.height), (556, 152));
        assert_eq!(placed.x + placed.width as i32, 1920 - 16);
        assert_eq!(placed.y + placed.height as i32, 1040 - 16);
    }

    #[test]
    fn follows_the_scale_factor() {
        let placed = placement(FULL_HD, 1.5);
        assert_eq!((placed.width, placed.height), (834, 228));
        assert_eq!(placed.x + placed.width as i32, 1920 - 24);
    }

    #[test]
    fn a_work_area_with_a_negative_origin_is_respected() {
        // A monitor to the left of and above the primary one; the taskbar is on the right.
        let work = Placement {
            x: -2560,
            y: -200,
            width: 2500,
            height: 1400,
        };
        let placed = placement(work, 1.0);
        assert_eq!(placed.x + placed.width as i32, -2560 + 2500 - 16);
        assert_eq!(placed.y + placed.height as i32, -200 + 1400 - 16);
    }

    #[test]
    fn never_leaves_a_small_work_area() {
        let work = Placement {
            x: 100,
            y: 50,
            width: 300,
            height: 90,
        };
        let placed = placement(work, 1.0);
        assert!(placed.x >= work.x && placed.y >= work.y);
        assert!(placed.x + placed.width as i32 <= work.x + work.width as i32);
        assert!(placed.y + placed.height as i32 <= work.y + work.height as i32);
    }

    #[test]
    fn the_panel_keeps_its_size_inside_the_larger_window() {
        assert_eq!(WIDTH - VIE_LEFT, 372.0);
        assert_eq!(HEIGHT - VIE_TOP, 124.0);
        assert_eq!(BACKGROUND.3, 0, "the window must be fully transparent");
    }

    #[test]
    fn a_broken_scale_factor_counts_as_one() {
        for scale in [0.0, -2.0, f64::NAN, f64::INFINITY] {
            assert_eq!(placement(FULL_HD, scale), placement(FULL_HD, 1.0));
            assert_eq!(settled_shape(556, 152, scale), settled_shape(556, 152, 1.0));
        }
    }

    fn inside(shape: &Shape, x: i32, y: i32) -> bool {
        shape.rounded.contains(x, y) || shape.plain.contains(x, y)
    }

    #[test]
    fn the_compact_shape_keeps_the_panel_and_vie_and_frees_the_rest() {
        let shape = settled_shape(556, 152, 1.0);
        let panel = Rect {
            left: 184,
            top: 28,
            right: 556,
            bottom: 152,
        };
        assert_eq!(shape.rounded, panel, "the panel box of popup.css");
        assert_eq!(shape.radius, 8);
        // Every corner of Vie's measured hold and still picture is inside.
        for (x, y) in [
            (22, 14),
            (183, 14),
            (22, 151),
            (183, 151),
            (24, 4),
            (172, 4),
        ] {
            assert!(inside(&shape, x, y), "Vie at ({x}, {y}) would be clipped");
        }
        // The strip above the panel and the far left edge take no clicks.
        for (x, y) in [(300, 10), (555, 0), (200, 27), (0, 0), (5, 100), (11, 151)] {
            assert!(!inside(&shape, x, y), "({x}, {y}) still blocks the desktop");
        }
    }

    #[test]
    fn the_compact_shape_follows_the_scale_factor() {
        let placed = placement(FULL_HD, 1.5);
        let shape = settled_shape(placed.width, placed.height, 1.5);
        assert_eq!((shape.rounded.left, shape.rounded.top), (276, 42));
        assert_eq!((shape.rounded.right, shape.rounded.bottom), (834, 228));
        assert_eq!(shape.radius, 12);
        assert_eq!((shape.plain.left, shape.plain.top), (18, 6));
        assert_eq!(
            shape.plain.right, shape.rounded.left,
            "Vie's corner meets the panel"
        );
    }

    #[test]
    fn the_compact_shape_never_leaves_a_small_window() {
        let shape = settled_shape(100, 20, 2.0);
        for rect in [shape.rounded, shape.plain] {
            assert!(rect.left >= 0 && rect.top >= 0);
            assert!(rect.left <= rect.right && rect.top <= rect.bottom);
            assert!(rect.right <= 100 && rect.bottom <= 20);
        }
        assert!(shape.radius <= 10);
    }
}
