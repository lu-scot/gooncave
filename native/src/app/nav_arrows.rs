use super::*;

const PEEK_SECONDS: f64 = 1.2;
/// Phones have no mouse to find the arrows with, so nothing announces them there.
const PEEKS: bool = !cfg!(any(target_os = "android", target_os = "ios"));
const FADE_SECONDS: f64 = 0.2;
const SHADE: f32 = 0.35;
/// The app's playback row stays clear below the arrows of a video.
const PLAYBACK_ROW: f64 = 64.;
const EDGE_PADDING: f64 = 20.;

/// Which of the two arrows can be used, previous first.
pub(super) type Sides = [bool; 2];

#[derive(Default)]
pub(super) struct NavArrows {
    pointer: Option<Vec2d>,
    alpha: [f32; 2],
    drawn_at: f64,
    peek: Option<(String, f64)>,
    pub(super) frame: NextFrame,
    /// The arrow under the mouse as last drawn, with the area it takes.
    pub(super) hovered: Option<(isize, Rect)>,
}

pub(super) fn index(direction: isize) -> usize {
    usize::from(direction > 0)
}

fn width(media: Rect) -> f64 {
    (media.size.x * 0.15).min(80.)
}

pub(super) fn at(media: Rect, point: Vec2d, sides: Sides) -> Option<isize> {
    [-1, 1]
        .into_iter()
        .find(|side| sides[index(*side)] && band(media, *side, false).contains(point))
}

fn band(media: Rect, direction: isize, video: bool) -> Rect {
    let width = width(media);
    Rect {
        pos: media.pos
            + dvec2(
                if direction < 0 {
                    0.
                } else {
                    media.size.x - width
                },
                0.,
            ),
        size: dvec2(
            width,
            (media.size.y - if video { PLAYBACK_ROW } else { 0. }).max(0.),
        ),
    }
}

/// The part of an arrow a screen reader points at.
pub(super) fn control(media: Rect, direction: isize) -> Rect {
    let band = band(media, direction, false);
    let height = band.size.y.min(44.);
    Rect {
        pos: band.pos + dvec2(0., (band.size.y - height) * 0.5),
        size: dvec2(band.size.x, height),
    }
}

impl NavArrows {
    /// Follows the mouse. A finger hides the arrows: phones step with a swipe.
    pub(super) fn follow(&mut self, event: &Event) -> bool {
        match event {
            Event::MouseMove(e) => {
                let before = self.pointer.replace(e.abs);
                before != self.pointer
            }
            Event::TouchUpdate(_) | Event::MouseLeave(_) | Event::Pause => {
                self.pointer.take().is_some()
            }
            _ => false,
        }
    }

    fn step(&mut self, target: [bool; 2], now: f64, reduced: bool) -> bool {
        let change = ((now - self.drawn_at).clamp(0., 0.05) / FADE_SECONDS) as f32;
        self.drawn_at = now;
        let mut moving = false;
        for (alpha, shown) in self.alpha.iter_mut().zip(target) {
            let goal = f32::from(u8::from(shown));
            *alpha = if reduced {
                goal
            } else if *alpha < goal {
                (*alpha + change).min(goal)
            } else {
                (*alpha - change).max(goal)
            };
            moving |= *alpha != goal;
        }
        moving
    }
}

impl Gallery {
    /// Draws the arrows over the picture. `peek` names the file whose arrows show briefly
    /// when it opens.
    pub(super) fn draw_nav_arrows(
        &mut self,
        cx: &mut Cx2d,
        media: Rect,
        sides: Sides,
        video: bool,
        peek: Option<&str>,
    ) {
        let now = cx.seconds_since_app_start();
        let peeking = peek.filter(|_| PEEKS).is_some_and(|id| {
            let since = match &self.nav_arrows.peek {
                Some((seen, since)) if seen == id => *since,
                _ => {
                    self.nav_arrows.peek = Some((id.into(), now));
                    now
                }
            };
            now - since < PEEK_SECONDS
        });
        let hovered = self.nav_arrows.pointer.and_then(|point| {
            [-1, 1].into_iter().find(|side| {
                sides[index(*side)] && band(media, *side, video).contains(point)
            })
        });
        self.nav_arrows.hovered = hovered.map(|side| (side, band(media, side, video)));
        let shown = [-1, 1].map(|side| sides[index(side)] && (peeking || hovered == Some(side)));
        let reduced = tween::tween_ticker_ref(cx).reduced_motion;
        if self.nav_arrows.step(shown, now, reduced) || peeking {
            self.nav_arrows.frame = cx.new_next_frame();
        }
        let ink = Vec4f::from_u32(self.palette().foreground_soft);
        for side in [-1, 1] {
            let alpha = self.nav_arrows.alpha[index(side)];
            if alpha == 0. || !sides[index(side)] {
                continue;
            }
            let bounds = band(media, side, video);
            let (left, right) = if side < 0 {
                (SHADE * alpha, 0.)
            } else {
                (0., SHADE * alpha)
            };
            // The shader reads the shade at the left and right end from the colour.
            self.nav_shade.color = vec4(left, right, 0., 0.);
            self.nav_shade.draw_abs(cx, bounds);
            let glyph = if side < 0 { "‹" } else { "›" };
            self.nav_glyph.color = vec4(ink.x, ink.y, ink.z, ink.w * alpha);
            let text = self
                .nav_glyph
                .layout(cx, 0., 0., None, false, Align::default(), glyph);
            let size = dvec2(
                f64::from(text.size_in_lpxs.width),
                f64::from(text.size_in_lpxs.height),
            );
            let x = if side < 0 {
                bounds.pos.x + EDGE_PADDING
            } else {
                bounds.pos.x + bounds.size.x - EDGE_PADDING - size.x
            };
            self.nav_glyph.draw_abs(
                cx,
                dvec2(x, bounds.pos.y + (bounds.size.y - size.y) * 0.5),
                glyph,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MEDIA: Rect = Rect {
        pos: Vec2d { x: 24., y: 16. },
        size: Vec2d { x: 600., y: 400. },
    };

    #[test]
    fn only_a_side_that_leads_somewhere_takes_the_click() {
        let left = dvec2(30., 200.);
        let right = dvec2(620., 200.);
        assert_eq!(at(MEDIA, left, [true, true]), Some(-1));
        assert_eq!(at(MEDIA, right, [true, true]), Some(1));
        assert_eq!(at(MEDIA, left, [false, true]), None);
        assert_eq!(at(MEDIA, dvec2(300., 200.), [true, true]), None);
        assert_eq!(at(MEDIA, dvec2(30., 420.), [true, true]), None);
    }

    #[test]
    fn a_video_keeps_its_playback_row() {
        let row = dvec2(30., MEDIA.pos.y + MEDIA.size.y - 30.);
        assert!(band(MEDIA, -1, false).contains(row));
        assert!(!band(MEDIA, -1, true).contains(row));
    }

    #[test]
    fn screen_reader_control_lies_inside_the_clickable_band() {
        for side in [-1, 1] {
            let center = control(MEDIA, side).center();
            assert_eq!(at(MEDIA, center, [true, true]), Some(side));
        }
    }

    #[test]
    fn arrows_fade_and_skip_the_fade_with_reduced_motion() {
        let mut arrows = NavArrows::default();
        assert!(arrows.step([true, false], 0.05, false));
        assert!(arrows.alpha[0] > 0. && arrows.alpha[0] < 1.);
        assert_eq!(arrows.alpha[1], 0.);
        assert!(!arrows.step([true, false], 0.06, true));
        assert_eq!(arrows.alpha, [1., 0.]);
        assert!(arrows.step([false, false], 0.1, false));
    }
}
