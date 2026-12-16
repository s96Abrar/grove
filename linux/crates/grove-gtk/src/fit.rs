//! A box that reports its allocated width, so the main header can drop
//! optional labels (path chip, shortcut text, the performance label) at the
//! 1000 px minimum window width instead of clipping them. GTK 4 has no size
//! breakpoints without libadwaita.
use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;
use std::cell::{Cell, RefCell};

mod imp {
    use super::*;

    pub type WidthCallback = Box<dyn Fn(i32)>;

    #[derive(Default)]
    pub struct FitBox {
        pub on_width: RefCell<Option<WidthCallback>>,
        pub last: Cell<i32>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for FitBox {
        const NAME: &'static str = "GroveFitBox";
        type Type = super::FitBox;
        type ParentType = gtk::Box;
    }

    impl ObjectImpl for FitBox {}

    impl WidgetImpl for FitBox {
        fn size_allocate(&self, width: i32, height: i32, baseline: i32) {
            self.parent_size_allocate(width, height, baseline);
            if self.last.replace(width) != width {
                // Visibility may not change during allocation: decide on the next main-loop turn.
                let widget = self.obj().clone();
                glib::idle_add_local_once(move || {
                    let width = widget.imp().last.get();
                    if let Some(callback) = widget.imp().on_width.borrow().as_ref() {
                        callback(width);
                    }
                });
            }
        }
    }

    impl BoxImpl for FitBox {}
}

glib::wrapper! {
    pub struct FitBox(ObjectSubclass<imp::FitBox>)
        @extends gtk::Box, gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget, gtk::Orientable;
}

impl FitBox {
    pub fn new(spacing: i32) -> FitBox {
        let fit: FitBox = glib::Object::builder().build();
        fit.set_orientation(gtk::Orientation::Horizontal);
        fit.set_spacing(spacing);
        fit
    }

    /// `callback` runs with the new width after each allocation that changed it.
    pub fn connect_width(&self, callback: impl Fn(i32) + 'static) {
        *self.imp().on_width.borrow_mut() = Some(Box::new(callback));
    }
}

/// How many optional labels to drop for `available` pixels: the first level whose width fits.
/// `width_at(level)` measures the header with that many labels dropped.
pub fn level_for(available: i32, levels: usize, width_at: impl Fn(usize) -> i32) -> usize {
    (0..levels).find(|level| width_at(*level) <= available).unwrap_or(levels)
}

#[cfg(test)]
mod tests {
    use super::level_for;

    #[test]
    fn drops_labels_until_the_header_fits() {
        let widths = [900, 820, 760, 700, 650];
        assert_eq!(level_for(1000, 5, |level| widths[level]), 0);
        assert_eq!(level_for(800, 5, |level| widths[level]), 2);
        assert_eq!(level_for(600, 5, |level| widths[level]), 5);
    }
}
