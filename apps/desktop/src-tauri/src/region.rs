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
}

impl fmt::Display for RegionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Handle(error) => write!(f, "no native window handle: {error}"),
            Self::Region => f.write_str("the window region could not be created"),
            Self::Window => f.write_str("the window region could not be set"),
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

#[cfg(windows)]
#[allow(unsafe_code)] // The crate's single exception, see lib.rs and the notes below.
mod native {
    //! The five Win32 functions this needs, declared by hand so no new dependency is added. Their
    //! signatures are from the Windows SDK (`wingdi.h`, `winuser.h`); every handle is a pointer.
    //!
    //! Unsafe use, and why it is sound:
    //! * the `Create*Rgn` functions take plain integers and return a new region or null; a null is
    //!   checked before the handle is used;
    //! * `CombineRgn` and `DeleteObject` get only regions this module created and still owns
    //!   (`Region`), never a freed one: `Region` deletes its handle exactly once, in `drop`;
    //! * `SetWindowRgn` gets the popup's own, live window handle (from Tauri, on the window's
    //!   thread). On success the system owns the region and it must not be deleted, so ownership
    //!   leaves `Region` first (`into_raw`); on failure it is deleted here.

    use std::ffi::c_void;
    use std::ptr::null_mut;

    use super::{Rect, RegionError, Shape};

    type Handle = *mut c_void;

    /// `CombineRgn` mode: the union of both regions.
    const RGN_OR: i32 = 2;
    /// `CombineRgn` result on failure.
    const ERROR: i32 = 0;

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
}
