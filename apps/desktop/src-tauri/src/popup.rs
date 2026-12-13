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

use klauvie_app::dto::PopupEvent;
use tauri::{
    AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindowBuilder,
    Wry, window::Color,
};

use crate::window;

/// Label of the popup window; `capabilities/popup.json` is bound to it.
pub const POPUP_WINDOW: &str = "popup";
/// The popup window's full state, `PopupView` JSON. Sent to an existing popup window only.
pub const POPUP_UPDATE_EVENT: &str = "popup://update";
/// Sent to the main window when the user opens a popup. The payload is the receipt string.
pub const POPUP_OPEN_EVENT: &str = "popup://open";

/// Popup size in logical pixels; the physical size follows the monitor's scale factor.
const WIDTH: f64 = 372.0;
const HEIGHT: f64 = 124.0;
/// Gap between the popup and the work area's edges, in logical pixels.
const MARGIN: f64 = 16.0;
/// The warm dark surface (`#2D2629`), so no white shows before the page paints.
const BACKGROUND: Color = Color(45, 38, 41, 255);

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

/// Applies one popup state: shows or updates the window, or destroys it. Called from the
/// runtime's thread; the window work itself runs on the main thread, in order.
pub fn apply(app: &AppHandle<Wry>, event: PopupEvent) {
    let handle = app.clone();
    if let Err(error) = app.run_on_main_thread(move || {
        if let Err(error) = apply_now(&handle, event) {
            eprintln!("Klauvie could not update its popup: {error}");
        }
    }) {
        eprintln!("Klauvie could not reach its popup window thread: {error}");
    }
}

fn apply_now(app: &AppHandle<Wry>, event: PopupEvent) -> tauri::Result<()> {
    let existing = app.get_webview_window(POPUP_WINDOW);
    match event {
        PopupEvent::Hide => match existing {
            Some(window) => close(&window),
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
                if !window.is_visible().unwrap_or(true) {
                    window.show()?;
                }
                window.emit(POPUP_UPDATE_EVENT, &view)
            }
            // A new window reads the state itself (`popup_current`) once its page is ready.
            None => create(app),
        },
    }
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
        .shadow(true)
        .background_color(BACKGROUND)
        // Shown without activation and unable to take the focus: the active app keeps it.
        .focused(false)
        .focusable(false)
        .build()?;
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
        assert_eq!((placed.width, placed.height), (372, 124));
        assert_eq!(placed.x + placed.width as i32, 1920 - 16);
        assert_eq!(placed.y + placed.height as i32, 1040 - 16);
    }

    #[test]
    fn follows_the_scale_factor() {
        let placed = placement(FULL_HD, 1.5);
        assert_eq!((placed.width, placed.height), (558, 186));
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
    fn a_broken_scale_factor_counts_as_one() {
        for scale in [0.0, -2.0, f64::NAN, f64::INFINITY] {
            assert_eq!(placement(FULL_HD, scale), placement(FULL_HD, 1.0));
        }
    }
}
