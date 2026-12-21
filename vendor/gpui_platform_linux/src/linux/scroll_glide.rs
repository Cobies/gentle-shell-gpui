//! Eased emission for discrete mouse-wheel notches on Linux.
//!
//! Linux desktops glide a wheel notch (GTK, Chromium) instead of teleporting
//! the content, while GPUI delivers a whole notch as one `ScrollEvent`. The
//! X11 backend keeps the pending line delta and emits it in small, bounded
//! steps on a steady timer with an exponential ease-out. Bounding both the
//! queue and each step keeps rapid wheel bursts smooth instead of turning
//! queued notches into one huge jump or a long delayed tail. Continuous input
//! (touchpads, high-resolution wheels) is applied as it arrives so it stays
//! attached to the fingers.

use std::time::Duration;

/// Timer step: two steps per 60 Hz frame keep frame-to-frame motion even.
pub(crate) const GLIDE_FRAME: Duration = Duration::from_millis(8);
/// Time constant of the ease-out: ~22 % of the pending delta leaves per
/// 8 ms step, ~90 % within 90 ms.
const GLIDE_TIME_CONSTANT_SECS: f32 = 0.032;
/// Largest delta (in lines) one step may emit. At two steps per 60 Hz frame
/// this caps the scroll at ~120 px per frame (~7,200 px/s), so a burst
/// never teleports the content across the screen.
const GLIDE_MAX_STEP_LINES: f32 = 2.0;
/// Largest pending delta kept for both axes together. Excess notches from a
/// fast spin are dropped instead of building a multi-second delayed tail.
const GLIDE_MAX_PENDING_LINES: f32 = 16.0;
/// Remainder under which the rest is emitted at once, ending the glide.
const GLIDE_EPSILON_LINES: f32 = 0.01;

/// Pending wheel movement in lines for both axes.
#[derive(Default, Debug)]
pub(crate) struct Glide {
    x: f32,
    y: f32,
}

impl Glide {
    /// Adds a wheel delta (in lines) to the pending glide. Opposite
    /// directions cancel, so reversing turns around from the current spot.
    /// Pending movement is capped so a burst cannot queue an endless tail.
    pub(crate) fn add(&mut self, x: f32, y: f32) {
        if x == 0.0 && y == 0.0 {
            return;
        }
        self.x = (self.x + x).clamp(-GLIDE_MAX_PENDING_LINES, GLIDE_MAX_PENDING_LINES);
        self.y = (self.y + y).clamp(-GLIDE_MAX_PENDING_LINES, GLIDE_MAX_PENDING_LINES);
    }

    pub(crate) fn is_active(&self) -> bool {
        self.x != 0.0 || self.y != 0.0
    }

    /// Emits the part of the pending delta due after `elapsed`, or `None`
    /// once the glide has ended.
    pub(crate) fn step(&mut self, elapsed: Duration) -> Option<(f32, f32)> {
        if !self.is_active() {
            return None;
        }
        let elapsed = elapsed.as_secs_f32().clamp(0.001, 0.1);
        let keep = (-elapsed / GLIDE_TIME_CONSTANT_SECS).exp();
        let mut x = self.x * (1.0 - keep);
        let mut y = self.y * (1.0 - keep);
        // Cap the step, allowing a slightly larger catch-up after a delayed
        // timer but never a teleport.
        let frames = (elapsed / GLIDE_FRAME.as_secs_f32()).clamp(1.0, 2.0);
        let limit = GLIDE_MAX_STEP_LINES * frames;
        let largest = x.abs().max(y.abs());
        if largest > limit {
            let scale = limit / largest;
            x *= scale;
            y *= scale;
        }
        self.x -= x;
        self.y -= y;
        if self.x.abs() < GLIDE_EPSILON_LINES && self.y.abs() < GLIDE_EPSILON_LINES {
            x += self.x;
            y += self.y;
            self.x = 0.0;
            self.y = 0.0;
        }
        Some((x, y))
    }

    pub(crate) fn clear(&mut self) {
        self.x = 0.0;
        self.y = 0.0;
    }
}

/// Whether a delta (already in lines) is a discrete wheel notch rather than
/// continuous touchpad/high-resolution motion. A notch arrives as one
/// `SCROLL_LINES` step, possibly multiplied by the number of notches merged
/// into one event.
pub(crate) fn is_discrete_notch(x: f32, y: f32) -> bool {
    x.abs().max(y.abs()) >= crate::linux::platform::SCROLL_LINES * 0.9
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_notch_glides_over_frames_and_keeps_its_total() {
        let mut glide = Glide::default();
        let lines = crate::linux::platform::SCROLL_LINES;
        glide.add(0.0, -lines);
        let mut steps = Vec::new();
        while let Some(step) = glide.step(GLIDE_FRAME) {
            steps.push(step);
            assert!(!glide.is_active() || steps.len() < 100);
        }
        assert!(steps.len() > 2, "a notch should glide over several frames");
        let first = steps[0].1.abs();
        assert!(
            (0.5..GLIDE_MAX_STEP_LINES).contains(&first),
            "first step should start quickly and stay bounded: {first}"
        );
        let body = &steps[..steps.len().saturating_sub(1)];
        for pair in body.windows(2) {
            assert!(
                pair[1].1.abs() <= pair[0].1.abs() + 1e-4,
                "steps should ease out: {pair:?}"
            );
        }
        let total: f32 = steps.iter().map(|step| step.1).sum();
        assert!(
            (total + lines).abs() < 1e-3,
            "the notch total should be preserved: {total}"
        );
    }

    #[test]
    fn rapid_bursts_are_bounded_and_do_not_queue_an_endless_tail() {
        let mut glide = Glide::default();
        glide.add(0.0, -GLIDE_MAX_PENDING_LINES * 10.0);
        let mut total = 0.0;
        let mut steps = 0;
        while let Some((x, y)) = glide.step(GLIDE_FRAME) {
            assert_eq!(x, 0.0);
            assert!(
                y.abs() <= GLIDE_MAX_STEP_LINES + 1e-3,
                "one step must stay bounded: {y}"
            );
            total += y;
            steps += 1;
            assert!(steps < 100);
        }
        assert!(
            (total + GLIDE_MAX_PENDING_LINES).abs() < 1e-3,
            "pending movement is capped: {total}"
        );
        assert!(steps <= 40, "the capped queue drains briefly: {steps}");
    }

    #[test]
    fn pending_notches_accumulate_and_reverse_together() {
        let mut glide = Glide::default();
        glide.add(0.0, -4.0);
        let first = glide.step(GLIDE_FRAME).expect("the notch starts a glide");
        assert!(first.1 < 0.0);
        glide.add(0.0, 4.0);
        let mut total = first.1;
        while let Some(step) = glide.step(GLIDE_FRAME) {
            total += step.1;
        }
        assert!(
            total.abs() < 1e-3,
            "the opposite notch cancels the pending one: {total}"
        );
    }

    #[test]
    fn an_empty_glide_emits_nothing() {
        let mut glide = Glide::default();
        assert!(!glide.is_active());
        assert_eq!(glide.step(GLIDE_FRAME), None);
    }

    #[test]
    fn glide_preserves_total_after_stalled_and_short_frames() {
        for ms in [1u64, 8, 16, 33, 50, 1000] {
            let mut glide = Glide::default();
            glide.add(0.0, -5.0);
            let mut sum = 0.0f32;
            while let Some((x, y)) = glide.step(Duration::from_millis(ms)) {
                assert_eq!(x, 0.0);
                sum += y;
                assert!(y.abs() <= 2.0 * GLIDE_MAX_STEP_LINES + 1e-3);
            }
            assert!((sum + 5.0).abs() < 1e-4, "{ms} ms: {sum}");
        }
    }

    #[test]
    fn an_opposite_delta_cancels_the_pending_glide() {
        let mut glide = Glide::default();
        glide.add(-2.0, 3.0);
        glide.add(2.0, -3.0);
        assert!(!glide.is_active());
        assert!(glide.step(GLIDE_FRAME).is_none());
    }

    #[test]
    fn classifies_notches_and_continuous_deltas() {
        let lines = crate::linux::platform::SCROLL_LINES;
        assert_eq!(lines, 5.0);
        assert!(is_discrete_notch(0.0, -lines * 0.9));
        assert!(!is_discrete_notch(0.0, -lines * 0.8999));
        assert!(is_discrete_notch(-2.0 * lines, 0.0));
        assert!(!is_discrete_notch(0.0, -lines * 0.2));
        assert!(!is_discrete_notch(0.0, 0.0));
    }
}
