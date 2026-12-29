use super::explore::detail::{PoolAction, Pools, Related};
use super::*;
use crate::appearance::Section;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum LibrarySectionAction {
    Pool(PoolAction),
    Related(usize),
}

#[derive(Default)]
pub(super) struct LibrarySections {
    pub(super) pools: Pools,
    pub(super) related: Related,
    pub(super) height: f64,
    show_pools: bool,
    show_related: bool,
}

impl LibrarySections {
    pub(super) fn draw(
        &mut self,
        gallery: &mut Gallery,
        cx: &mut Cx2d,
        left: f64,
        y: f64,
        width: f64,
    ) -> f64 {
        let appearance = gallery.welcome.appearance;
        self.show_pools = appearance.shows(Section::Pools);
        self.show_related = appearance.shows(Section::Related);
        let mut bottom = y;
        if self.show_pools {
            bottom = self.pools.draw(gallery, cx, left, bottom, width);
        }
        if self.show_related {
            bottom = self.related.draw(gallery, cx, left, bottom, width);
        }
        self.height = bottom - y;
        bottom
    }

    pub(super) fn tap(&self, start: Vec2d, end: Vec2d) -> Option<LibrarySectionAction> {
        if self.show_pools {
            if let Some(action) = self.pools.tap(start, end) {
                return Some(LibrarySectionAction::Pool(action));
            }
        }
        self.show_related
            .then(|| self.related.tap(start, end))
            .flatten()
            .map(LibrarySectionAction::Related)
    }

    pub(super) fn contains_related(&self, point: Vec2d) -> bool {
        self.show_related && self.related.contains(point)
    }

    pub(super) fn scroll(&mut self, start: Vec2d, dx: f64) -> bool {
        self.show_related && self.related.scroll(start, dx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn undrawn_sections_do_not_handle_gestures() {
        let mut sections = LibrarySections::default();
        let point = dvec2(20., 30.);
        assert_eq!(sections.tap(point, point), None);
        assert!(!sections.contains_related(point));
        assert!(!sections.scroll(point, 100.));
        assert_eq!(sections.height, 0.);
    }
}
