use makepad_widgets::*;
use std::time::Instant;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Page {
    Library,
    Explore,
    Welcome,
    Settings(u8),
    LibraryDetail(usize),
    ExploreDetail(usize, usize),
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Travel {
    DetailIn,
    DetailOut,
    SlideIn,
    SlideOut,
    Picture(bool),
}

impl Travel {
    fn between(from: Page, to: Page) -> Option<Self> {
        use Page::*;
        if from == to {
            return None;
        }
        match (from, to) {
            (LibraryDetail(previous), LibraryDetail(next)) => Some(Self::Picture(next > previous)),
            (ExploreDetail(_, previous), ExploreDetail(_, next)) => {
                Some(Self::Picture(next > previous))
            }
            (_, LibraryDetail(_) | ExploreDetail(_, _)) => Some(Self::DetailIn),
            (LibraryDetail(_) | ExploreDetail(_, _), _) => Some(Self::DetailOut),
            (Settings(from), Settings(to)) => Some(if to > from {
                Self::SlideIn
            } else {
                Self::SlideOut
            }),
            _ => None,
        }
    }

    fn duration(self) -> f64 {
        match self {
            Self::DetailIn | Self::SlideIn | Self::SlideOut => 0.4,
            Self::DetailOut => 0.25,
            Self::Picture(_) => 0.22,
        }
    }

    fn progress(self, elapsed: f64) -> f64 {
        let t = (elapsed / self.duration()).clamp(0., 1.);
        if self == Self::DetailOut {
            tween::Easing::CubicBezier {
                x1: 0.3,
                y1: 0.,
                x2: 1.,
                y2: 1.,
            }
        } else {
            tween::Easing::CubicBezier {
                x1: 0.2,
                y1: 0.,
                x2: 0.,
                y2: 1.,
            }
        }
        .map(t)
    }

    /// How much of the page that opens or closes shows; the others stay solid.
    fn opacity(self, elapsed: f64) -> Option<f64> {
        match self {
            Self::DetailIn => Some(self.progress(elapsed)),
            Self::DetailOut => Some(1. - self.progress(elapsed)),
            _ => None,
        }
    }

    fn transforms(self, elapsed: f64, width: f64) -> (Mat4f, Mat4f, bool) {
        let progress = self.progress(elapsed);
        let remaining = 1. - progress;
        let mut incoming = Mat4f::identity();
        let mut leaving = Mat4f::identity();
        match self {
            Self::DetailIn => incoming.v[13] = (64. * remaining) as f32,
            Self::DetailOut => leaving.v[13] = (64. * progress) as f32,
            Self::SlideIn => {
                incoming.v[12] = (width * remaining) as f32;
                leaving.v[12] = (-width * 0.3 * progress) as f32;
            }
            Self::SlideOut => {
                incoming.v[12] = (-width * 0.3 * remaining) as f32;
                leaving.v[12] = (width * progress) as f32;
            }
            Self::Picture(next) => {
                let direction = if next { 1. } else { -1. };
                incoming.v[12] = (width * remaining * direction) as f32;
                leaving.v[12] = (-width * progress * direction) as f32;
            }
        }
        (
            incoming,
            leaving,
            matches!(self, Self::DetailOut | Self::SlideOut),
        )
    }
}

/// A picture of a whole page, so that it can fade as one: its parts overlap, and fading each of
/// them would show the ones below. It takes a window-sized texture, so it lives only while a page
/// opens or closes.
struct Fade {
    pass: DrawPass,
    list: DrawList2d,
    color: Texture,
    _depth: Texture,
}

impl Fade {
    fn new(cx: &mut Cx) -> Self {
        let pass = DrawPass::new_with_name(cx, "page fade");
        let color = Texture::new_with_format(
            cx,
            TextureFormat::RenderBGRAu8 {
                size: TextureSize::Auto,
                initial: true,
            },
        );
        let depth = Texture::new_with_format(
            cx,
            TextureFormat::DepthD32 {
                size: TextureSize::Auto,
                initial: true,
            },
        );
        pass.set_color_texture(
            cx,
            &color,
            DrawPassClearColor::ClearWith(vec4(0., 0., 0., 0.)),
        );
        pass.set_depth_texture(cx, &depth, DrawPassClearDepth::ClearWith(1.));
        Self {
            pass,
            list: DrawList2d::new(cx),
            color,
            _depth: depth,
        }
    }

    fn begin(&mut self, cx: &mut Cx2d, size: Vec2d) {
        let dpi = cx.current_dpi_factor();
        cx.make_child_pass(&self.pass);
        cx.begin_pass(&self.pass, Some(dpi));
        self.pass.set_size(cx, size);
        self.list.begin_always(cx);
        cx.begin_unclipped_root_turtle(size, Layout::flow_overlay());
    }

    fn end(&mut self, cx: &mut Cx2d, quad: &mut DrawCachedQuad, size: Vec2d, opacity: f64) {
        cx.end_pass_sized_turtle_no_clip();
        self.list.end(cx);
        cx.end_pass(&self.pass);
        quad.draw_vars.set_texture(0, &self.color);
        quad.draw_vars
            .set_dyn_instance(cx, live_id!(opacity), &[opacity as f32]);
        quad.draw_abs(
            cx,
            Rect {
                pos: dvec2(0., 0.),
                size,
            },
        );
    }
}

struct Hero {
    source: Rect,
    texture: Texture,
}

fn interpolate_rect(from: Rect, to: Rect, progress: f64) -> Rect {
    Rect {
        pos: from.pos + (to.pos - from.pos) * progress,
        size: from.size + (to.size - from.size) * progress,
    }
}

#[derive(Default)]
pub(super) struct Motion {
    pub(super) list: Option<DrawList2d>,
    leaving: Option<DrawList2d>,
    pub(super) frame: NextFrame,
    page: Option<Page>,
    travel: Option<(Travel, Instant)>,
    awaiting_frame: bool,
    fade: Option<Fade>,
    opacity: Option<f64>,
    candidate: Option<Hero>,
    hero: Option<Hero>,
    pub(super) recording: bool,
    pub(super) shell: Option<Shell>,
}

pub(super) enum Shell {
    Chrome,
    Navigation(Option<usize>, bool),
}

impl Motion {
    pub(super) fn advance(
        &mut self,
        cx: &mut Cx2d,
        page: Page,
        frame: Rect,
        enabled: bool,
    ) -> (Mat4f, Mat4f, bool) {
        if self.page != Some(page) {
            self.travel = self
                .page
                .and_then(|previous| Travel::between(previous, page))
                .map(|travel| (travel, Instant::now()));
            self.awaiting_frame = enabled && self.travel.is_some();
            self.hero = if enabled
                && matches!(page, Page::LibraryDetail(_) | Page::ExploreDetail(_, _))
                && matches!(self.travel, Some((Travel::DetailIn, _)))
            {
                self.candidate.take()
            } else {
                self.candidate = None;
                None
            };
            self.leaving = if self.travel.is_some() && enabled {
                self.list.take()
            } else {
                None
            };
            self.page = Some(page);
        }
        self.opacity = None;
        if !enabled {
            self.travel = None;
            self.awaiting_frame = false;
            self.leaving = None;
            self.hero = None;
        }
        let Some((travel, started)) = self.travel else {
            self.fade = None;
            return (Mat4f::identity(), Mat4f::identity(), false);
        };
        let elapsed = if self.awaiting_frame {
            0.
        } else {
            started.elapsed().as_secs_f64()
        };
        if elapsed >= travel.duration() {
            self.travel = None;
            self.leaving = None;
            self.fade = None;
            return (Mat4f::identity(), Mat4f::identity(), false);
        }
        self.opacity = travel.opacity(elapsed);
        self.frame = cx.new_next_frame();
        let width = if matches!(travel, Travel::SlideIn | Travel::SlideOut)
            && frame.size.x >= super::chrome::WIDE
        {
            frame.size.x - super::chrome::menu_width(frame.size.x)
        } else {
            frame.size.x
        };
        travel.transforms(elapsed, width)
    }

    pub(super) fn moving(&self) -> bool {
        self.travel.is_some()
    }

    /// Sends what is drawn until `end_fade` to the picture of the page that opens or closes.
    /// Returns nothing when the page is solid.
    pub(super) fn begin_fade(&mut self, cx: &mut Cx2d) -> Option<(Vec2d, f64)> {
        let opacity = self.opacity?;
        let size = cx.current_pass_size();
        self.fade
            .get_or_insert_with(|| Fade::new(cx))
            .begin(cx, size);
        Some((size, opacity))
    }

    pub(super) fn end_fade(
        &mut self,
        cx: &mut Cx2d,
        quad: &mut DrawCachedQuad,
        (size, opacity): (Vec2d, f64),
    ) {
        if let Some(fade) = &mut self.fade {
            fade.end(cx, quad, size, opacity);
        }
    }

    pub(super) fn on_frame(&mut self) {
        if self.awaiting_frame {
            if let Some((_, started)) = &mut self.travel {
                *started = Instant::now();
            }
            self.awaiting_frame = false;
        }
    }

    pub(super) fn hero_active(&self) -> bool {
        self.travel.is_some() && self.hero.is_some()
    }

    pub(super) fn hero_texture(&self) -> Option<&Texture> {
        self.hero.as_ref().map(|hero| &hero.texture)
    }

    pub(super) fn draw_leaving(&mut self, cx: &mut Cx2d, transform: &Mat4f) {
        if let Some(list) = &mut self.leaving {
            if list.begin_maybe(cx, false).is_redrawing() {
                list.end(cx);
            }
            list.set_view_transform(cx, transform);
        }
    }
}

impl super::Gallery {
    pub(super) fn prepare_library_hero(&mut self, index: usize) {
        self.page_motion.candidate = None;
        if self.detail.is_some() || self.explore.open || self.trash.open {
            return;
        }
        if !self.files.get(index).is_some_and(|file| {
            file.media_type.as_deref() != Some("VIDEO")
                && file
                    .width
                    .zip(file.height)
                    .is_some_and(|(w, h)| w > 0 && h > 0)
        }) {
            return;
        }
        let Some(tile) = self
            .visible_grid_tiles()
            .find(|tile| tile.index == index)
            .copied()
        else {
            return;
        };
        let Some(texture) = self.files[index]
            .thumb_path
            .as_ref()
            .and_then(|path| self.images.get(path))
            .and_then(Option::as_ref)
            .cloned()
        else {
            return;
        };
        self.page_motion.candidate = Some(Hero {
            source: self.grid_tile_bounds(&tile),
            texture,
        });
    }

    pub(super) fn prepare_explore_hero(&mut self, index: usize) {
        self.page_motion.candidate = self
            .explore
            .hero_tile(index)
            .map(|(source, texture)| Hero { source, texture });
    }

    pub(super) fn draw_page_hero(&mut self, cx: &mut Cx2d, frame: Rect) {
        let Some(hero) = &self.page_motion.hero else {
            return;
        };
        let Some((travel, started)) = self.page_motion.travel else {
            return;
        };
        let target = if self.explore.open {
            let Some(target) = self.explore.hero_target(frame) else {
                return;
            };
            target
        } else {
            let Some(detail) = &self.detail else { return };
            let file = &self.files[detail.index];
            let Some((width, height)) = file
                .width
                .zip(file.height)
                .filter(|(w, h)| *w > 0 && *h > 0)
            else {
                return;
            };
            let layout = detail.layout(frame, file);
            detail
                .zoom
                .fit(layout.media, dvec2(width as f64, height as f64))
        };
        let elapsed = if self.page_motion.awaiting_frame {
            0.
        } else {
            started.elapsed().as_secs_f64()
        };
        let bounds = interpolate_rect(hero.source, target, travel.progress(elapsed));
        let radius = self.picture.border_radius;
        self.picture.border_radius = 8.;
        super::draw_thumbnail(cx, &mut self.picture, &hero.texture, bounds);
        self.picture.border_radius = radius;
    }

    pub(super) fn draw_motion_shell(&mut self, cx: &mut Cx2d, frame: Rect) {
        match self.page_motion.shell.take() {
            Some(Shell::Chrome) => self.chrome_draw(cx, frame),
            Some(Shell::Navigation(selected, root_notice)) => {
                let previous = self.chrome.settings_root_notice;
                self.chrome.settings_root_notice = root_notice;
                self.draw_navigation(cx, frame, selected);
                self.chrome.settings_root_notice = previous;
            }
            None => {}
        }
    }

    pub(super) fn motion_page(&self) -> Page {
        if self.welcome_open() {
            Page::Welcome
        } else if self.settings.open {
            Page::Settings(u8::from(!self.at_settings_root()))
        } else if self.following.open {
            Page::Settings(1)
        } else if self.accounts.open {
            Page::Settings(self.accounts.settings_depth())
        } else if self.explore.open {
            if let Some((index, position)) = self.explore.motion_detail() {
                Page::ExploreDetail(index, position)
            } else {
                Page::Explore
            }
        } else if let Some(detail) = &self.detail {
            Page::LibraryDetail(detail.index)
        } else if self.trash.open {
            Page::Settings(1)
        } else {
            Page::Library
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_frame_starts_clock_once() {
        let earlier = Instant::now() - std::time::Duration::from_secs(1);
        let mut motion = Motion {
            travel: Some((Travel::DetailIn, earlier)),
            awaiting_frame: true,
            ..Default::default()
        };
        motion.on_frame();
        let started = motion.travel.unwrap().1;
        assert!(started > earlier);
        assert!(!motion.awaiting_frame);
        motion.on_frame();
        assert_eq!(motion.travel.unwrap().1, started);
    }

    #[test]
    fn only_an_opening_or_closing_page_fades_and_it_does_so_completely() {
        let ends = |travel: Travel| {
            (
                travel.opacity(0.),
                travel.opacity(travel.duration()),
            )
        };
        assert_eq!(ends(Travel::DetailIn), (Some(0.), Some(1.)));
        assert_eq!(ends(Travel::DetailOut), (Some(1.), Some(0.)));
        assert_eq!(ends(Travel::SlideIn), (None, None));
        assert_eq!(ends(Travel::Picture(true)), (None, None));
    }

    #[test]
    fn hero_bounds_interpolate_position_and_size() {
        let from = Rect {
            pos: dvec2(12., 20.),
            size: dvec2(100., 80.),
        };
        let to = Rect {
            pos: dvec2(40., 10.),
            size: dvec2(300., 200.),
        };
        assert_eq!(interpolate_rect(from, to, 0.), from);
        assert_eq!(interpolate_rect(from, to, 1.), to);
        let middle = interpolate_rect(from, to, 0.5);
        assert_eq!(middle.pos, dvec2(26., 15.));
        assert_eq!(middle.size, dvec2(200., 140.));
    }

    #[test]
    fn transitions_follow_navigation_and_do_not_restart_on_redraw() {
        assert_eq!(Travel::between(Page::Library, Page::Library), None);
        assert_eq!(
            Travel::between(Page::Library, Page::LibraryDetail(3)),
            Some(Travel::DetailIn)
        );
        assert_eq!(
            Travel::between(Page::LibraryDetail(3), Page::LibraryDetail(4)),
            Some(Travel::Picture(true))
        );
        assert_eq!(
            Travel::between(Page::LibraryDetail(4), Page::LibraryDetail(3)),
            Some(Travel::Picture(false))
        );
        assert_eq!(
            Travel::between(Page::ExploreDetail(30, 3), Page::ExploreDetail(4, 4)),
            Some(Travel::Picture(true))
        );
        assert_eq!(
            Travel::between(Page::ExploreDetail(4, 4), Page::ExploreDetail(30, 3)),
            Some(Travel::Picture(false))
        );
        assert_eq!(
            Travel::between(Page::LibraryDetail(4), Page::Library),
            Some(Travel::DetailOut)
        );
        assert_eq!(
            Travel::between(Page::Settings(0), Page::Settings(1)),
            Some(Travel::SlideIn)
        );
        assert_eq!(
            Travel::between(Page::Settings(1), Page::Settings(0)),
            Some(Travel::SlideOut)
        );
    }

    #[test]
    fn nested_settings_slide_only_when_depth_changes() {
        for depth in 0..3 {
            let parent = Page::Settings(depth);
            let child = Page::Settings(depth + 1);
            assert_eq!(Travel::between(parent, child), Some(Travel::SlideIn));
            assert_eq!(Travel::between(child, parent), Some(Travel::SlideOut));
            assert_eq!(Travel::between(child, child), None);
            assert_eq!(Travel::between(Page::Explore, child), None);
        }
    }

    #[test]
    fn transitions_start_offset_and_finish_at_rest() {
        for travel in [
            Travel::DetailIn,
            Travel::DetailOut,
            Travel::SlideIn,
            Travel::SlideOut,
            Travel::Picture(true),
            Travel::Picture(false),
        ] {
            let (start, old_start, _) = travel.transforms(0., 400.);
            let (end, old_end, _) = travel.transforms(travel.duration(), 400.);
            assert_eq!(old_start.v, Mat4f::identity().v);
            assert_eq!(end.v, Mat4f::identity().v);
            if travel == Travel::DetailOut {
                assert_eq!(start.v, Mat4f::identity().v);
                assert_eq!(old_end.v[13], 64.);
            } else {
                assert_ne!(start.v, Mat4f::identity().v);
            }
        }
    }
}
