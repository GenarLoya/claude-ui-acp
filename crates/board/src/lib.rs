#![recursion_limit = "512"]

#[path = "core/lib.rs"]
pub mod core;
#[path = "render/lib.rs"]
pub mod render;
#[path = "ui/lib.rs"]
pub mod ui;

pub use core::*;

pub use render::{rough::*, shape::*};
pub use ui::*;

/// GPUI and the parts of its kit that a board needs.
pub mod kit {
    pub use gpui::{prelude::*, *};
    pub use gpui_base as base;

    /// Lets the tests find an element by its id.
    pub trait TestSupportExt: InteractiveElement + Sized {
        fn test_support(mut self) -> Self {
            match self.interactivity().element_id.clone() {
                Some(id) => self.debug_selector(move || id.to_string()),
                None => self,
            }
        }
    }

    impl<E: InteractiveElement> TestSupportExt for E {}
}
