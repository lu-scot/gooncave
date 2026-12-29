use makepad_widgets::{dvec2, tween, Cx2d, Event, NextFrame, Rect, Vec2d};
use std::time::Instant;

const MAX_ZOOM: f64 = 8.;
const DOUBLE_TAP_ZOOM: f64 = 2.5;
const WHEEL_DIVISOR: f64 = 400.;
const SWIPE_FRACTION: f64 = 0.22;
const SWIPE_MAX_DISTANCE: f64 = 140.;
const FLING_MIN_DISTANCE: f64 = 28.;
const FLING_MIN_SPEED: f64 = 0.45;
pub const AXIS_THRESHOLD: f64 = 8.;
const AXIS_DOMINANCE: f64 = 2.;

const PULL_GIVE: f64 = 0.5;
const FULLSCREEN_SHRINK: f64 = 0.25;
const PULL_SETTLE_SECONDS: f64 = 0.22;
const PULL_FLIP_SECONDS: f64 = 0.25;

#[derive(Default)]
enum PullDrag {
    #[default]
    Idle,
    Tracking,
    Vertical(f64),
}

struct PullMotion {
    from: Rect,
    started: Instant,
    committed: bool,
}

#[derive(Default)]
pub(crate) struct FullscreenPull {
    drag: PullDrag,
    motion: Option<PullMotion>,
    last_picture: Option<(bool, Rect)>,
    frame: NextFrame,
}

impl FullscreenPull {
    pub(crate) fn begin(&mut self, eligible: bool) {
        self.drag = if eligible {
            PullDrag::Tracking
        } else {
            PullDrag::Idle
        };
    }

    pub(crate) fn follow(&mut self, fullscreen: bool, delta: Vec2d) -> bool {
        if matches!(self.drag, PullDrag::Idle) {
            return false;
        }
        if matches!(self.drag, PullDrag::Tracking) {
            let across = delta.x.abs();
            let along = delta.y.abs();
            if across < AXIS_THRESHOLD && along < AXIS_THRESHOLD {
                return false;
            }
            if across >= AXIS_THRESHOLD && across > along * AXIS_DOMINANCE
                || !fullscreen && delta.y < 0.
            {
                self.drag = PullDrag::Idle;
                return false;
            }
        }
        self.motion = None;
        self.drag = PullDrag::Vertical(if fullscreen { delta.y } else { delta.y.max(0.) });
        true
    }

    /// The release is owned by the pull once the vertical axis has been chosen.
    pub(crate) fn finish(
        &mut self,
        fullscreen: bool,
        seconds: f64,
        height: f64,
        picture: Option<Rect>,
        cancelled: bool,
    ) -> Option<bool> {
        let PullDrag::Vertical(dy) = std::mem::take(&mut self.drag) else {
            return None;
        };
        let committed =
            !cancelled && (fullscreen || dy > 0.) && travel_commits(dy, seconds, height);
        if let Some(picture) = picture {
            self.last_picture = None;
            self.motion = Some(PullMotion {
                from: pulled_picture(picture, fullscreen, dy, height),
                started: Instant::now(),
                committed,
            });
        }
        Some(committed)
    }

    pub(crate) fn redraws(&self, event: &Event) -> bool {
        self.frame.is_event(event).is_some()
    }

    /// Returns the moving picture and whether it needs clipping to the whole
    /// frame instead of the resting media slot.
    pub(crate) fn picture(
        &mut self,
        cx: &mut Cx2d,
        fitted: Rect,
        fullscreen: bool,
        height: f64,
    ) -> (Rect, bool) {
        let (picture, moving) = self.picture_at(
            fitted,
            fullscreen,
            height,
            Instant::now(),
            tween::tween_ticker_ref(cx).reduced_motion,
        );
        if self.motion.is_some() {
            self.frame = cx.new_next_frame();
        }
        (picture, moving)
    }

    fn picture_at(
        &mut self,
        fitted: Rect,
        fullscreen: bool,
        height: f64,
        now: Instant,
        reduced: bool,
    ) -> (Rect, bool) {
        if let PullDrag::Vertical(dy) = self.drag {
            return (pulled_picture(fitted, fullscreen, dy, height), true);
        }
        if let Some((was_fullscreen, from)) = self.last_picture.replace((fullscreen, fitted)) {
            if was_fullscreen != fullscreen && from != fitted && !reduced {
                self.motion = Some(PullMotion {
                    from,
                    started: now,
                    committed: true,
                });
            }
        }
        if let Some(motion) = &self.motion {
            let (duration, easing) = if motion.committed {
                (
                    PULL_FLIP_SECONDS,
                    tween::Easing::CubicBezier {
                        x1: 0.2,
                        y1: 0.,
                        x2: 0.,
                        y2: 1.,
                    },
                )
            } else {
                (
                    PULL_SETTLE_SECONDS,
                    tween::Easing::CubicBezier {
                        x1: 0.22,
                        y1: 1.,
                        x2: 0.36,
                        y2: 1.,
                    },
                )
            };
            let elapsed = now.saturating_duration_since(motion.started).as_secs_f64();
            if elapsed < duration && !reduced {
                let t = easing.map(elapsed / duration);
                let picture = Rect {
                    pos: motion.from.pos + (fitted.pos - motion.from.pos) * t,
                    size: motion.from.size + (fitted.size - motion.from.size) * t,
                };
                self.last_picture = Some((fullscreen, picture));
                return (picture, true);
            }
            self.motion = None;
        }
        (fitted, false)
    }
}

fn pulled_picture(picture: Rect, fullscreen: bool, dy: f64, height: f64) -> Rect {
    if fullscreen {
        let scale = 1. - (dy.abs() / height.max(1.)).min(1.) * FULLSCREEN_SHRINK;
        let size = picture.size * scale;
        Rect {
            pos: picture.pos + dvec2(0., dy) + (picture.size - size) * 0.5,
            size,
        }
    } else {
        Rect {
            pos: picture.pos + dvec2(0., dy * PULL_GIVE),
            ..picture
        }
    }
}

fn travel_commits(distance: f64, seconds: f64, extent: f64) -> bool {
    let distance = distance.abs();
    let fling =
        distance > FLING_MIN_DISTANCE && distance / (seconds * 1000.).max(1.) > FLING_MIN_SPEED;
    fling || distance > SWIPE_MAX_DISTANCE.min(extent * SWIPE_FRACTION)
}

#[derive(Clone, Copy, Default, PartialEq, Debug, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DoubleTap {
    #[default]
    Zoom,
    Exit,
}

#[derive(Clone, Copy)]
pub struct MediaLayout {
    pub media: Rect,
    pub back: Option<Rect>,
    pub toggle: Rect,
}

impl MediaLayout {
    pub fn new(frame: Rect, image: Vec2d, fullscreen: bool) -> Self {
        Self::with_gutter(frame, image, fullscreen, 0.)
    }

    pub(crate) fn with_gutter(frame: Rect, image: Vec2d, fullscreen: bool, gutter: f64) -> Self {
        let button = dvec2(44., 44.);
        if fullscreen {
            let edge = if frame.size.x >= 1024. { 24. } else { 20. };
            return Self {
                media: frame,
                back: None,
                toggle: Rect {
                    pos: frame.pos + frame.size - button - dvec2(edge + 9., edge + 9.),
                    size: button,
                },
            };
        }
        let inset = if frame.size.x < 768. {
            dvec2(16., 12.)
        } else {
            dvec2(28., 8.)
        };
        let width = (frame.size.x - gutter - 2. * inset.x).max(0.);
        let aspect = if image.x > 0. && image.y > 0. {
            image.x / image.y
        } else {
            4. / 3.
        };
        let height = (width / aspect).min(frame.size.y * 0.8);
        let media = Rect {
            pos: frame.pos + inset,
            size: dvec2(width, height),
        };
        let margin = dvec2(12., 12.);
        Self {
            media,
            back: Some(Rect {
                pos: media.pos + margin,
                size: button,
            }),
            toggle: Rect {
                pos: media.pos + media.size - button - margin,
                size: button,
            },
        }
    }
}

#[test]
fn media_uses_the_file_aspect_and_reserves_room_for_details() {
    let frame = Rect {
        pos: dvec2(0., 24.),
        size: dvec2(390., 844.),
    };
    let normal = MediaLayout::new(frame, dvec2(480., 320.), false);
    assert_eq!(normal.media.pos, dvec2(16., 36.));
    assert_eq!(normal.media.size, dvec2(358., 358. / 1.5));
    assert!(normal.back.unwrap().contains(dvec2(50., 70.)));
    assert!(normal.toggle.contains(dvec2(340., 239.)));
    let tall = MediaLayout::new(frame, dvec2(100., 900.), false);
    assert_eq!(tall.media.size.y, 844. * 0.8);
    let full = MediaLayout::new(frame, dvec2(480., 320.), true);
    assert_eq!(full.media, frame);
    assert!(full.back.is_none());
    assert!(full.toggle.contains(dvec2(339., 817.)));
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Zoom {
    pub scale: f64,
    pub offset: Vec2d,
}

impl Default for Zoom {
    fn default() -> Self {
        Self {
            scale: 1.,
            offset: Vec2d::default(),
        }
    }
}

impl Zoom {
    pub fn fit(self, frame: Rect, image: Vec2d) -> Rect {
        let size = image * ((frame.size.x / image.x).min(frame.size.y / image.y) * self.scale);
        Rect {
            pos: frame.pos + (frame.size - size) * 0.5 + self.offset,
            size,
        }
    }

    pub fn transform(self, from: Vec2d, to: Vec2d, factor: f64, size: Vec2d) -> Self {
        let scale = (self.scale * factor).clamp(1., MAX_ZOOM);
        let offset = to - (from - self.offset) * (scale / self.scale);
        let limit = size * ((scale - 1.) * 0.5);
        Self {
            scale,
            offset: dvec2(
                offset.x.clamp(-limit.x, limit.x),
                offset.y.clamp(-limit.y, limit.y),
            ),
        }
    }

    pub fn wheel(self, delta: f64, pointer: Vec2d, size: Vec2d) -> Self {
        self.transform(pointer, pointer, (-delta / WHEEL_DIVISOR).exp(), size)
    }

    pub fn double_tap(
        self,
        fullscreen: &mut bool,
        action: DoubleTap,
        pointer: Vec2d,
        size: Vec2d,
    ) -> Self {
        if self.scale <= 1. && (!*fullscreen || action == DoubleTap::Exit) {
            *fullscreen = !*fullscreen;
            return Self::default();
        }
        self.toggle(pointer, size)
    }

    fn toggle(self, pointer: Vec2d, size: Vec2d) -> Self {
        if self.scale > 1. {
            Self::default()
        } else {
            self.transform(pointer, pointer, DOUBLE_TAP_ZOOM, size)
        }
    }
}

pub fn swipe(delta: Vec2d, seconds: f64, width: f64) -> isize {
    let distance = delta.x.abs();
    if distance < AXIS_THRESHOLD || distance <= delta.y.abs() * AXIS_DOMINANCE {
        return 0;
    }
    if travel_commits(distance, seconds, width) {
        if delta.x < 0. {
            1
        } else {
            -1
        }
    } else {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fits_without_cropping_and_anchors_zoom() {
        let size = dvec2(400., 800.);
        let frame = Rect {
            pos: dvec2(10., 10.),
            size,
        };
        let zoom = Zoom::default();
        let image = zoom.fit(frame, dvec2(800., 400.));
        assert_eq!(image.pos, dvec2(10., 310.));
        assert_eq!(image.size, dvec2(400., 200.));
        let p = dvec2(60., -20.);
        let enlarged = zoom.toggle(p, size);
        assert_eq!(enlarged.offset + p * enlarged.scale, p);
        assert_eq!(enlarged.toggle(p, size), zoom);
        let dragged = enlarged.transform(p, dvec2(1000., -1000.), 1., size);
        assert_eq!(dragged.offset, dvec2(300., -600.));
        assert_eq!(dragged.wheel(5000., p, size), zoom);
        assert_eq!(zoom.wheel(-5000., p, size).scale, 8.);
    }
    #[test]
    fn double_tap_enters_before_zoom_and_resets_before_exit() {
        let mut full = false;
        let size = dvec2(400., 800.);
        let at = dvec2(80., -40.);
        let zoom = Zoom::default().double_tap(&mut full, DoubleTap::Zoom, at, size);
        assert!(full && zoom == Zoom::default());
        let zoom = zoom.double_tap(&mut full, DoubleTap::Zoom, at, size);
        assert!(full && zoom.scale > 1.);
        assert_eq!(zoom.offset + at * zoom.scale, at);
        let zoom = zoom.double_tap(&mut full, DoubleTap::Exit, at, size);
        assert!(full && zoom == Zoom::default());
        zoom.double_tap(&mut full, DoubleTap::Exit, at, size);
        assert!(!full);
    }
    #[test]
    fn fullscreen_changes_animate_from_the_last_visible_picture_and_respect_reduced_motion() {
        use std::time::Duration;
        let mut pull = FullscreenPull::default();
        let start = Instant::now();
        let small = Rect {
            pos: dvec2(20., 60.),
            size: dvec2(200., 100.),
        };
        let large = Rect {
            pos: dvec2(0., 200.),
            size: dvec2(400., 200.),
        };
        assert_eq!(
            pull.picture_at(small, false, 600., start, false),
            (small, false)
        );
        assert_eq!(
            pull.picture_at(large, true, 600., start, false),
            (small, true)
        );
        let mid = start + Duration::from_millis(100);
        let (picture, moving) = pull.picture_at(large, true, 600., mid, false);
        assert!(moving && picture.size.x > 200. && picture.size.x < 400.);
        assert_eq!(picture.size.x, 2. * picture.size.y);
        assert_eq!(
            pull.picture_at(small, false, 600., mid, false),
            (picture, true)
        );
        assert_eq!(
            pull.picture_at(small, false, 600., mid + Duration::from_millis(250), false),
            (small, false)
        );
        assert_eq!(
            pull.picture_at(large, true, 600., mid, true),
            (large, false)
        );
    }

    #[test]
    fn video_slot_reaches_each_resting_layout_without_animating_resize() {
        let mut pull = FullscreenPull::default();
        let start = Instant::now();
        let slot = Rect {
            pos: dvec2(16., 92.),
            size: dvec2(358., 201.),
        };
        let screen = Rect {
            pos: dvec2(0., 0.),
            size: dvec2(390., 844.),
        };
        let end = start + std::time::Duration::from_millis(250);
        pull.picture_at(slot, false, 844., start, false);
        assert_eq!(
            pull.picture_at(screen, true, 844., start, false),
            (slot, true)
        );
        assert_eq!(
            pull.picture_at(screen, true, 844., end, false),
            (screen, false)
        );
        assert_eq!(
            pull.picture_at(slot, false, 844., end, false),
            (screen, true)
        );
        let done = end + std::time::Duration::from_millis(250);
        assert_eq!(
            pull.picture_at(slot, false, 844., done, false),
            (slot, false)
        );
        let resized = Rect {
            size: dvec2(700., 394.),
            ..slot
        };
        assert_eq!(
            pull.picture_at(resized, false, 844., done, false),
            (resized, false)
        );
    }

    #[test]
    fn pull_locks_vertical_travel_but_leaves_sideways_and_upward_entry() {
        let mut pull = FullscreenPull::default();
        for delta in [dvec2(12., 1.), dvec2(1., -12.)] {
            pull.begin(true);
            assert!(!pull.follow(false, delta));
            assert!(!pull.follow(false, dvec2(0., 160.)));
            assert_eq!(pull.finish(false, 0.4, 844., None, false), None);
        }
        pull.begin(false);
        assert!(!pull.follow(false, dvec2(0., 160.)));
        pull.begin(true);
        assert!(!pull.follow(false, dvec2(3., 7.)));
        assert!(pull.follow(false, dvec2(10., 8.)));
        assert!(pull.follow(false, dvec2(90., 30.)));
        assert_eq!(pull.finish(false, 0.08, 844., None, false), Some(false));
    }

    #[test]
    fn pull_commits_on_distance_or_fling_and_never_on_cancel() {
        let mut pull = FullscreenPull::default();
        for (fullscreen, travel, seconds, cancel, expected) in [
            (false, 140., 1., false, false),
            (false, 141., 1., false, true),
            (false, 30., 0.05, false, true),
            (false, 28., 0.01, false, false),
            (true, -141., 1., false, true),
            (true, 141., 1., false, true),
            (true, -170., 1., true, false),
        ] {
            pull.begin(true);
            assert!(pull.follow(fullscreen, dvec2(0., travel)));
            assert_eq!(
                pull.finish(fullscreen, seconds, 844., None, cancel),
                Some(expected)
            );
        }
    }

    #[test]
    fn pulled_picture_follows_with_give_or_shrinks_about_its_center() {
        let picture = Rect {
            pos: dvec2(100., 100.),
            size: dvec2(200., 400.),
        };
        let entry = pulled_picture(picture, false, 80., 800.);
        assert_eq!(entry.pos, dvec2(100., 140.));
        assert_eq!(entry.size, picture.size);
        let exit = pulled_picture(picture, true, -800., 800.);
        assert_eq!(exit.size, dvec2(150., 300.));
        assert_eq!(exit.pos, dvec2(125., -650.));
    }

    #[test]
    fn swipe_ignores_diagonals_and_short_drags() {
        assert_eq!(swipe(dvec2(-100., 51.), 0.05, 390.), 0);
        assert_eq!(swipe(dvec2(-100., 1.), 1., 390.), 1);
        assert_eq!(swipe(dvec2(30., 0.), 0.05, 1024.), -1);
        assert_eq!(swipe(dvec2(30., 0.), 1., 1024.), 0);
        assert_eq!(swipe(dvec2(145., 0.), 1., 1024.), -1);
    }
}

#[cfg(any(test, target_os = "android"))]
#[derive(Debug, PartialEq)]
pub(crate) enum FrameAction {
    Show,
    Wait,
    Loop,
    End,
}

#[cfg(any(test, target_os = "android"))]
pub(crate) fn frame_action(
    pts_ms: Option<u64>,
    now: u64,
    duration_ms: u64,
    seeking: bool,
    playing: bool,
) -> FrameAction {
    match pts_ms {
        Some(pts) if seeking || pts <= now => FrameAction::Show,
        Some(_) => FrameAction::Wait,
        None if playing && now >= duration_ms => FrameAction::Loop,
        None if seeking && !playing => FrameAction::End,
        None => FrameAction::Wait,
    }
}

#[cfg(test)]
mod playback_tests {
    use super::{frame_action, FrameAction::*};
    #[test]
    fn paused_seek_displays_the_first_decoded_frame_even_between_timestamps() {
        assert_eq!(frame_action(Some(5541), 5520, 8000, true, false), Show);
        assert_eq!(frame_action(Some(5583), 5520, 8000, false, false), Wait);
        assert_eq!(frame_action(Some(5583), 5583, 8000, false, true), Show);
    }
    #[test]
    fn retaining_the_last_frame_until_the_duration_preserves_pause_and_loop() {
        assert_eq!(frame_action(None, 2000, 8000, false, true), Wait);
        assert_eq!(frame_action(None, 7999, 8000, false, true), Wait);
        assert_eq!(frame_action(None, 8000, 8000, false, true), Loop);
        assert_eq!(frame_action(None, 4000, 8000, false, false), Wait);
        assert_eq!(frame_action(None, 8000, 8000, true, false), End);
        assert_eq!(frame_action(None, 500, 0, false, true), Loop);
    }
}
