//! A window's native shape (KL-014G.1 §7), behind a small platform interface.
//!
//! The popup window is transparent, but Windows still counts every pixel of its rectangle as part
//! of the window: a click on the empty space next to the panel lands on Klauvie instead of on the
//! application underneath. CSS `pointer-events` cannot change that, because the page only decides
//! what to do with a click the window has already taken. A *window region* is the native answer:
//! outside its region a window neither takes clicks nor draws, so those clicks reach whatever is
//! below it.
//!
//! The region clips drawing too, so it must cover everything the window draws; `popup.rs` decides
//! the shape and when to use it. This module only applies it. On other systems it does nothing.
//!
//! A shaped window has a side effect: Windows stops drawing its frame through the compositor, and
//! the classic drawing code takes over. That code paints an old title bar onto the window's
//! content whenever the window becomes active or inactive, even though the window has no
//! decorations (issue #61). `without_frame` turns that painting off.

use std::fmt;

use tauri::{WebviewWindow, Wry};

/// A rectangle in physical pixels, relative to the window's top-left corner. `right` and
/// `bottom` are exclusive.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Rect {
    #[cfg(test)]
    pub fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.left && x < self.right && y >= self.top && y < self.bottom
    }
}

/// A window shape: a rectangle with rounded corners (`radius` in physical pixels) joined with a
/// plain rectangle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shape {
    pub rounded: Rect,
    pub radius: i32,
    pub plain: Rect,
}

/// Why a shape could not be applied. The window then keeps the shape it had.
#[derive(Debug)]
pub enum RegionError {
    /// The native window handle is not available.
    Handle(tauri::Error),
    /// The system refused to create or join the region.
    Region,
    /// The system refused to give the window its region.
    Window,
    /// The system refused to turn the frame painting off.
    Frame,
}

impl fmt::Display for RegionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Handle(error) => write!(f, "no native window handle: {error}"),
            Self::Region => f.write_str("the window region could not be created"),
            Self::Window => f.write_str("the window region could not be set"),
            Self::Frame => f.write_str("the window frame painting could not be turned off"),
        }
    }
}

/// Gives `window` the `shape`, or its whole rectangle back with `None`. Must run on the main
/// thread (the window's thread).
#[cfg(windows)]
pub fn apply(window: &WebviewWindow<Wry>, shape: Option<Shape>) -> Result<(), RegionError> {
    let handle = window.hwnd().map_err(RegionError::Handle)?;
    native::set(handle.0.cast(), shape)
}

/// Other systems: the popup keeps its full rectangle (not supported yet, KL-014G.1 is Windows
/// first). Nothing is changed.
#[cfg(not(windows))]
pub fn apply(_window: &WebviewWindow<Wry>, _shape: Option<Shape>) -> Result<(), RegionError> {
    Ok(())
}

/// Stops Windows from painting its classic title bar and frame onto `window`, for as long as the
/// window lives. Only for a window without decorations. Must run on the main thread (the window's
/// thread), once per window.
#[cfg(windows)]
pub fn without_frame(window: &WebviewWindow<Wry>) -> Result<(), RegionError> {
    let handle = window.hwnd().map_err(RegionError::Handle)?;
    native::silence_frame(handle.0.cast())
}

/// Other systems paint no such frame. Nothing is changed.
#[cfg(not(windows))]
pub fn without_frame(_window: &WebviewWindow<Wry>) -> Result<(), RegionError> {
    Ok(())
}

#[cfg(windows)]
#[allow(unsafe_code)] // The crate's single exception, see lib.rs and the notes below.
mod native {
    //! The eight Win32 functions this needs, declared by hand so no new dependency is added. Their
    //! signatures are from the Windows SDK (`wingdi.h`, `winuser.h`, `commctrl.h`); every handle is
    //! a pointer.
    //!
    //! Unsafe use, and why it is sound:
    //! * the `Create*Rgn` functions take plain integers and return a new region or null; a null is
    //!   checked before the handle is used;
    //! * `CombineRgn` and `DeleteObject` get only regions this module created and still owns
    //!   (`Region`), never a freed one: `Region` deletes its handle exactly once, in `drop`;
    //! * `SetWindowRgn` gets the popup's own, live window handle (from Tauri, on the window's
    //!   thread). On success the system owns the region and it must not be deleted, so ownership
    //!   leaves `Region` first (`into_raw`); on failure it is deleted here.
    //! * `SetWindowSubclass` gets the popup's own, live window handle on the window's thread and
    //!   `frame_proc`, a function that lives as long as the program. The system calls it only on
    //!   that thread, for that window. It holds no data, reads no pointer and cannot panic; it
    //!   passes messages on with `DefSubclassProc` and takes itself off (`RemoveWindowSubclass`)
    //!   with the window's last message.

    use std::ffi::c_void;
    use std::ptr::null_mut;

    use super::{Rect, RegionError, Shape};

    type Handle = *mut c_void;

    /// `CombineRgn` mode: the union of both regions.
    const RGN_OR: i32 = 2;
    /// `CombineRgn` result on failure.
    const ERROR: i32 = 0;

    /// The window's frame has to be painted.
    const WM_NCPAINT: u32 = 0x0085;
    /// The window becomes active or inactive.
    const WM_NCACTIVATE: u32 = 0x0086;
    /// The last message a window gets.
    const WM_NCDESTROY: u32 = 0x0082;
    /// `WM_NCACTIVATE` with this `lparam` changes the state without painting the frame.
    const NO_REPAINT: isize = -1;
    /// Tells `frame_proc` apart from other subclasses with the same function; there are none.
    const FRAME_SUBCLASS: usize = 1;

    type SubclassProc = unsafe extern "system" fn(Handle, u32, usize, isize, usize, usize) -> isize;

    #[link(name = "gdi32")]
    unsafe extern "system" {
        fn CreateRectRgn(left: i32, top: i32, right: i32, bottom: i32) -> Handle;
        fn CreateRoundRectRgn(
            left: i32,
            top: i32,
            right: i32,
            bottom: i32,
            width: i32,
            height: i32,
        ) -> Handle;
        fn CombineRgn(destination: Handle, first: Handle, second: Handle, mode: i32) -> i32;
        fn DeleteObject(object: Handle) -> i32;
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        fn SetWindowRgn(window: Handle, region: Handle, redraw: i32) -> i32;
    }

    #[link(name = "comctl32")]
    unsafe extern "system" {
        fn SetWindowSubclass(window: Handle, proc: SubclassProc, id: usize, data: usize) -> i32;
        fn RemoveWindowSubclass(window: Handle, proc: SubclassProc, id: usize) -> i32;
        fn DefSubclassProc(window: Handle, message: u32, wparam: usize, lparam: isize) -> isize;
    }

    /// A region this module owns; deleted when dropped.
    struct Region(Handle);

    impl Region {
        fn checked(handle: Handle) -> Result<Self, RegionError> {
            if handle.is_null() {
                Err(RegionError::Region)
            } else {
                Ok(Self(handle))
            }
        }

        fn rect(r: Rect) -> Result<Self, RegionError> {
            // SAFETY: plain integers in; the result is checked for null.
            Self::checked(unsafe { CreateRectRgn(r.left, r.top, r.right, r.bottom) })
        }

        fn rounded(r: Rect, radius: i32) -> Result<Self, RegionError> {
            let corner = radius.max(0).saturating_mul(2);
            // SAFETY: plain integers in; the result is checked for null. This function leaves
            // out its right and bottom edge, hence the extra pixel.
            Self::checked(unsafe {
                CreateRoundRectRgn(r.left, r.top, r.right + 1, r.bottom + 1, corner, corner)
            })
        }

        /// Hands the region over; it is no longer deleted here.
        fn into_raw(self) -> Handle {
            let handle = self.0;
            std::mem::forget(self);
            handle
        }
    }

    impl Drop for Region {
        fn drop(&mut self) {
            // SAFETY: a live region created and owned by this value, deleted once.
            unsafe {
                DeleteObject(self.0);
            }
        }
    }

    pub fn set(window: Handle, shape: Option<Shape>) -> Result<(), RegionError> {
        let Some(shape) = shape else {
            // SAFETY: the popup's live window handle; a null region gives the window its whole
            // rectangle back.
            let done = unsafe { SetWindowRgn(window, null_mut(), 1) };
            return if done == 0 {
                Err(RegionError::Window)
            } else {
                Ok(())
            };
        };
        let joined = Region::rect(Rect {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        })?;
        let rounded = Region::rounded(shape.rounded, shape.radius)?;
        let plain = Region::rect(shape.plain)?;
        // SAFETY: three live regions owned here.
        if unsafe { CombineRgn(joined.0, rounded.0, plain.0, RGN_OR) } == ERROR {
            return Err(RegionError::Region);
        }
        let region = joined.into_raw();
        // SAFETY: the popup's live window handle and a live region. On success the system owns
        // the region; on failure it is still ours and is deleted.
        if unsafe { SetWindowRgn(window, region, 1) } == 0 {
            // SAFETY: the region was not taken by the window, so it is deleted once, here.
            unsafe {
                DeleteObject(region);
            }
            return Err(RegionError::Window);
        }
        Ok(())
    }

    pub fn silence_frame(window: Handle) -> Result<(), RegionError> {
        // SAFETY: the popup's live window handle, on its own thread; `frame_proc` is a plain
        // function with the expected signature and needs no data.
        if unsafe { SetWindowSubclass(window, frame_proc, FRAME_SUBCLASS, 0) } == 0 {
            Err(RegionError::Frame)
        } else {
            Ok(())
        }
    }

    /// Answers the two messages that make Windows paint a frame; everything else passes through.
    /// The window library still hears `WM_NCACTIVATE`, so its focus events do not change.
    unsafe extern "system" fn frame_proc(
        window: Handle,
        message: u32,
        wparam: usize,
        lparam: isize,
        id: usize,
        _data: usize,
    ) -> isize {
        let lparam = match message {
            WM_NCPAINT => return 0,
            WM_NCACTIVATE => NO_REPAINT,
            _ => lparam,
        };
        if message == WM_NCDESTROY {
            // SAFETY: the same window, function and id it was added with; called once, because no
            // message follows this one.
            unsafe {
                RemoveWindowSubclass(window, frame_proc, id);
            }
        }
        // SAFETY: called from inside a subclass function, with the message just received.
        unsafe { DefSubclassProc(window, message, wparam, lparam) }
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn a_missing_window_is_reported_and_not_ignored() {
        let nothing = std::ptr::null_mut();
        assert!(matches!(
            native::silence_frame(nothing),
            Err(RegionError::Frame)
        ));
        assert!(matches!(
            native::set(nothing, None),
            Err(RegionError::Window)
        ));
    }
}
