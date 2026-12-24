use std::sync::atomic::{AtomicBool, Ordering};

use crate::AppError;

/// The right to run an action that must not run twice at once. Dropping it gives the right back,
/// on every way out.
pub(crate) struct Turn<'a>(&'a AtomicBool);

impl<'a> Turn<'a> {
    pub(crate) fn take(busy: &'a AtomicBool) -> Result<Self, AppError> {
        if busy.swap(true, Ordering::AcqRel) {
            return Err(AppError::RateLimited);
        }
        Ok(Self(busy))
    }
}

impl Drop for Turn<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}
