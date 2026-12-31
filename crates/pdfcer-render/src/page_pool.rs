//! Reused storage for the page image.
//!
//! A new page-sized pixmap arrives from the allocator as zeroed memory no
//! one has touched, and the first write to each of its memory pages faults
//! it in: about a fifth of a plain text page's render time, paid again on
//! every page turn. A caller that has finished with a page hands the image
//! back through [`recycle_page_image`]; the next render on the thread
//! zeroes that storage and paints into it, so the pixels are exactly those
//! of a render into a new pixmap.

use std::cell::RefCell;

use tiny_skia::{IntSize, Pixmap};

/// Storage larger than this is released rather than kept.
const MAX_BYTES: usize = 256 << 20;

thread_local! {
    static SPARE: RefCell<Option<Vec<u8>>> = const { RefCell::new(None) };
}

/// Gives a finished page image's memory to the next page render on this
/// thread instead of freeing it.
///
/// Call it with [`RenderedPage::pixmap`](crate::RenderedPage::pixmap) once
/// its pixels have been copied out or presented. No later render's output
/// changes: reused storage is zeroed first. A thread keeps at most one
/// image, the largest handed back, until the thread ends.
pub fn recycle_page_image(pixmap: Pixmap) {
    keep(pixmap.take());
}

fn keep(data: Vec<u8>) {
    if data.capacity() > MAX_BYTES {
        return;
    }
    SPARE.with_borrow_mut(|spare| {
        if spare
            .as_ref()
            .is_none_or(|held| held.capacity() < data.capacity())
        {
            *spare = Some(data);
        }
    });
}

/// A fully transparent `width × height` pixmap, as [`Pixmap::new`] gives:
/// in recycled storage when the thread holds enough, else newly allocated.
pub(crate) fn take(width: u32, height: u32) -> Option<Pixmap> {
    let bytes = usize::try_from(u64::from(width) * u64::from(height) * 4).ok()?;
    let spare = SPARE.with_borrow_mut(|spare| match spare {
        Some(held) if bytes > 0 && held.capacity() >= bytes => spare.take(),
        _ => None,
    });
    let Some(mut data) = spare else {
        return Pixmap::new(width, height);
    };
    data.clear();
    data.resize(bytes, 0);
    Pixmap::from_vec(data, IntSize::from_wh(width, height)?)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn dirty(width: u32, height: u32) -> Vec<u8> {
        let mut pixmap = Pixmap::new(width, height).unwrap();
        pixmap.data_mut().fill(0xA5);
        pixmap.take()
    }

    #[test]
    fn recycled_storage_comes_back_transparent_at_the_asked_size() {
        keep(dirty(40, 30));
        for (w, h) in [(40, 30), (7, 9)] {
            let pixmap = take(w, h).unwrap();
            assert_eq!((pixmap.width(), pixmap.height()), (w, h));
            assert!(pixmap.data().iter().all(|&b| b == 0));
            keep(pixmap.take());
        }
        SPARE.with_borrow(|spare| assert!(spare.as_ref().unwrap().capacity() >= 40 * 30 * 4));
    }

    #[test]
    fn a_request_larger_than_the_spare_allocates_and_leaves_the_spare() {
        keep(dirty(4, 4));
        let pixmap = take(64, 64).unwrap();
        assert!(pixmap.data().iter().all(|&b| b == 0));
        SPARE.with_borrow(|spare| assert!(spare.is_some()));
        keep(pixmap.take());
        SPARE.with_borrow(|spare| assert!(spare.as_ref().unwrap().capacity() >= 64 * 64 * 4));
    }

    #[test]
    fn an_empty_size_is_refused_as_a_new_pixmap_refuses_it() {
        keep(dirty(4, 4));
        assert!(take(0, 4).is_none());
        assert!(take(4, 0).is_none());
    }
}
