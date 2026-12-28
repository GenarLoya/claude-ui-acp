//! Panels that slide open and closed instead of jumping.

use std::time::{Duration, Instant};

/// How long a panel takes to open or close. Tests see the end at once.
const DURATION: Duration = if cfg!(test) {
    Duration::ZERO
} else {
    Duration::from_millis(220)
};

/// A panel's way between shown and hidden.
#[derive(Default)]
pub(super) struct Slide {
    /// Whether it showed in the last frame.
    shown: bool,
    /// When it last started to open or close.
    since: Option<Instant>,
}

impl Slide {
    pub(super) fn new(shown: bool) -> Self {
        Self { shown, since: None }
    }

    /// How open the panel is, from 0 to 1, now that it should be `shown`, and
    /// whether it still moves.
    pub(super) fn open(&mut self, shown: bool) -> (f32, bool) {
        if shown != self.shown {
            // A turn half way starts from where the panel is.
            let done = self.progress();
            self.since = Some(Instant::now() - DURATION.mul_f32(1. - done));
            self.shown = shown;
        }
        let progress = self.progress();
        if progress >= 1. {
            self.since = None;
        }
        let eased = ease_out(progress);
        let open = if shown { eased } else { 1. - eased };
        (open, self.since.is_some())
    }

    fn progress(&self) -> f32 {
        match self.since {
            Some(since) if !DURATION.is_zero() => {
                (since.elapsed().as_secs_f32() / DURATION.as_secs_f32()).min(1.)
            }
            _ => 1.,
        }
    }
}

fn ease_out(t: f32) -> f32 {
    1. - (1. - t).powi(3)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_panel_ends_open_or_closed() {
        let mut slide = Slide::new(false);
        assert_eq!(slide.open(false), (0., false));
        assert_eq!(slide.open(true), (1., false));
        assert_eq!(slide.open(false), (0., false));
        assert_eq!(ease_out(0.5), 0.875);
    }
}
