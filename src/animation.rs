//! Frame-driven transitions with deterministic time for headless hosts.
use crate::*;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, Default)]
pub enum Easing {
    Linear,
    #[default]
    EaseOut,
    EaseInOut,
}
impl Easing {
    pub fn sample(self, t: f32) -> f32 {
        let t = t.clamp(0., 1.);
        match self {
            Self::Linear => t,
            Self::EaseOut => 1. - (1. - t).powi(3),
            Self::EaseInOut => t * t * (3. - 2. * t),
        }
    }
}

pub trait Interpolate: Copy + PartialEq + 'static {
    fn interpolate(self, end: Self, progress: f32) -> Self;
}
impl Interpolate for f32 {
    fn interpolate(self, end: Self, t: f32) -> Self {
        self + (end - self) * t
    }
}
impl Interpolate for Point {
    fn interpolate(self, end: Self, t: f32) -> Self {
        Self::new(self.x.interpolate(end.x, t), self.y.interpolate(end.y, t))
    }
}
impl Interpolate for Size {
    fn interpolate(self, end: Self, t: f32) -> Self {
        Self::new(
            self.width.interpolate(end.width, t),
            self.height.interpolate(end.height, t),
        )
    }
}
impl Interpolate for Color {
    fn interpolate(self, end: Self, t: f32) -> Self {
        let c = |a: u8, b: u8| (a as f32).interpolate(b as f32, t).round() as u8;
        Self::rgba(
            c(self.r, end.r),
            c(self.g, end.g),
            c(self.b, end.b),
            c(self.a, end.a),
        )
    }
}

type Step = Box<dyn FnMut(&mut Cx, Duration) -> bool>;
struct Track {
    id: u64,
    scope: ScopeId,
    step: Step,
}
#[derive(Default)]
pub(crate) struct Timeline {
    active: Vec<Track>,
    next: u64,
    last: Option<Instant>,
}
impl Timeline {
    pub(crate) fn active(&self) -> bool {
        !self.active.is_empty()
    }
    pub(crate) fn tick(&mut self) -> Duration {
        let now = Instant::now();
        self.last.replace(now).map_or(Duration::ZERO, |at| now - at)
    }
    pub(crate) fn advance(&mut self, rt: &mut Runtime, dt: Duration) {
        self.active
            .retain_mut(|a| rt.is_alive(a.scope) && rt.run(a.scope, |cx| (a.step)(cx, dt)));
        if !self.active() {
            self.last = None
        }
    }
}

impl Ui<'_> {
    /// Follow a value. Retargeting starts at the last interpolated value.
    pub fn animate<T: Interpolate>(
        &mut self,
        source: Read<T>,
        duration: Duration,
        easing: Easing,
    ) -> Read<T> {
        let initial = self.peek(|rx| source.get(rx));
        let shown = self.state(initial);
        let tree = self.tree.clone();
        let id = {
            let mut t = tree.borrow_mut();
            t.timeline.next += 1;
            t.timeline.next
        };
        self.effect(
            move |rx| source.get(rx),
            move |cx, end| {
                let start = shown.get(cx);
                let mut t = tree.borrow_mut();
                let timeline = &mut t.timeline;
                timeline.active.retain(|a| a.id != id);
                if start == end || duration.is_zero() {
                    shown.set(cx, end);
                    return;
                }
                if !timeline.active() {
                    timeline.last = Some(Instant::now())
                }
                let mut elapsed = Duration::ZERO;
                timeline.active.push(Track {
                    id,
                    scope: cx.scope(),
                    step: Box::new(move |cx, dt| {
                        elapsed = elapsed.saturating_add(dt);
                        let running = elapsed < duration;
                        let t = easing.sample(elapsed.as_secs_f32() / duration.as_secs_f32());
                        shown.set(
                            cx,
                            if running {
                                start.interpolate(end, t)
                            } else {
                                end
                            },
                        );
                        running
                    }),
                })
            },
        );
        shown.read()
    }
}
