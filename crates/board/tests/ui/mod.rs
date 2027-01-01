//! Finds and uses the elements of a window by their id, as `test_support` names them.
//! GPUI's kit has the same, but it does not build together with the app.

use gpui::{Bounds, Modifiers, MouseButton, Pixels, Point, Size, VisualTestContext, point, px};

pub struct Found {
    bounds: Bounds<Pixels>,
    window: Size<Pixels>,
}

impl Found {
    pub fn bounds(&self) -> Bounds<Pixels> {
        self.bounds
    }

    pub fn visible(&self) -> bool {
        let shown = self
            .bounds
            .intersect(&Bounds::new(Point::default(), self.window));
        shown.size.width > px(0.) && shown.size.height > px(0.)
    }
}

pub trait TestUi {
    fn render_frame(&mut self);
    fn try_find(&mut self, id: impl Into<String>) -> Option<Found>;
    fn find(&mut self, id: impl Into<String>) -> Found;
    fn click(&mut self, id: impl Into<String>);
    fn click_at(&mut self, id: impl Into<String>, offset: Point<Pixels>);
    fn drag(&mut self, from: Point<Pixels>, to: Point<Pixels>);
    fn press(&mut self, key: &str);
    fn input(&mut self, text: &str);
}

impl TestUi for VisualTestContext {
    fn render_frame(&mut self) {
        self.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
        });
    }

    fn try_find(&mut self, id: impl Into<String>) -> Option<Found> {
        let bounds = self.debug_bounds(id.into().leak())?;
        let window = self.update(|window, _| window.viewport_size());
        Some(Found { bounds, window })
    }

    fn find(&mut self, id: impl Into<String>) -> Found {
        let id = id.into();
        self.try_find(id.clone())
            .unwrap_or_else(|| panic!("there is no {id}"))
    }

    fn click(&mut self, id: impl Into<String>) {
        self.render_frame();
        let at = self.find(id).bounds.center();
        self.drag(at, at);
    }

    fn click_at(&mut self, id: impl Into<String>, offset: Point<Pixels>) {
        self.render_frame();
        let at = self.find(id).bounds.origin + offset;
        self.drag(at, at);
    }

    fn drag(&mut self, from: Point<Pixels>, to: Point<Pixels>) {
        let none = Modifiers::default();
        self.render_frame();
        self.simulate_mouse_move(from, None, none);
        self.render_frame();
        self.simulate_mouse_down(from, MouseButton::Left, none);
        self.render_frame();
        for step in 1..=8 {
            let way = step as f32 / 8.;
            let at = point(
                from.x + (to.x - from.x) * way,
                from.y + (to.y - from.y) * way,
            );
            self.simulate_mouse_move(at, MouseButton::Left, none);
            self.render_frame();
        }
        self.simulate_mouse_up(to, MouseButton::Left, none);
        self.render_frame();
    }

    fn press(&mut self, key: &str) {
        self.render_frame();
        self.simulate_keystrokes(key);
        self.render_frame();
    }

    fn input(&mut self, text: &str) {
        self.render_frame();
        self.simulate_input(text);
        self.render_frame();
    }
}
