//! The Library controls under the grid: the Load more footer while pages remain, and the Refresh
//! library button. Scrolling to the bottom also fetches the next page.

use super::Gallery;
use crate::app::Request;
use makepad_widgets::*;

const BUTTON_HEIGHT: f64 = 32.;
const BOTTOM_INSET: f64 = 12.;

fn load_more_key() -> u64 {
    live_id!(library_load_more).0
}
const LOADING_LABEL: &str = "Loading more files";
const LOAD_MORE: &str = "Load more";

impl Gallery {
    fn library_has_more(&self) -> bool {
        !self.trash.open
            && self.error.is_none()
            && self.total.is_some_and(|total| self.files.len() < total)
    }

    /// Asks for the next page unless one is loading, the grid is not ready or nothing is left.
    pub(in crate::app) fn request_library_page(&mut self, cx: &mut Cx) {
        if !self.ready || self.error.is_some() || self.loading || self.refresh {
            return;
        }
        if !self.total.is_none_or(|total| self.files.len() < total) {
            return;
        }
        self.loading = true;
        self.request(
            cx,
            if self.trash.open {
                Request::TrashPage(self.revision, self.files.len())
            } else {
                Request::Page(
                    self.revision,
                    self.query.clone(),
                    self.files.len(),
                    self.offline,
                )
            },
        );
    }

    /// Draws the footer with its top at `top` in window coordinates. The button keeps its bounds
    /// outside the viewport so Tab can scroll to it.
    pub(in crate::app) fn draw_library_footer(
        &mut self,
        cx: &mut Cx2d,
        rect: Rect,
        frame: Rect,
        top: f64,
    ) {
        self.chrome.more = None;
        if !self.library_has_more() {
            return;
        }
        let visible = top >= rect.pos.y && top + BUTTON_HEIGHT <= frame.pos.y + frame.size.y;
        if self.loading {
            if visible {
                self.draw_wave(cx, rect.pos.x + rect.size.x / 2., top, rect.size.x);
                self.draw_centered_line(cx, rect, top + 24., LOADING_LABEL);
            }
            return;
        }
        self.chrome.more = Some(self.draw_list_button(cx, rect, top, LOAD_MORE, visible));
    }

    /// The Refresh library pill at the bottom of the grid, shown when the library needs a refresh.
    pub(in crate::app) fn draw_library_refresh(&mut self, cx: &mut Cx2d, frame: Rect) {
        self.chrome.refresh = None;
        if self.trash.open
            || self.explore.open
            || !self.refresh
            || !self.selection.ids.is_empty()
            || self.detail.is_some()
            || self.bulk.adding.is_some()
        {
            return;
        }
        let label = "Refresh library";
        let width = self.pill_width(cx, label);
        let pos = dvec2(
            self.viewport.pos.x + (self.viewport.size.x - width) / 2.,
            frame.pos.y + frame.size.y - BOTTOM_INSET - BUTTON_HEIGHT,
        );
        let color = self.palette().button;
        self.chrome.refresh = Some(self.draw_pill(cx, pos, width, label, color, true));
    }

    /// Returns whether the tap landed on the button.
    pub(super) fn library_more_tap(&mut self, cx: &mut Cx, abs: Vec2d) -> bool {
        if !self.chrome.more.is_some_and(|bounds| bounds.contains(abs)) {
            return false;
        }
        self.request_library_page(cx);
        self.area.redraw(cx);
        true
    }

    pub(in crate::app) fn library_more_semantics(
        &self,
        out: &mut Vec<(u64, Option<u64>, makepad_platform::a11y_tree::Node)>,
    ) {
        use makepad_platform::{
            a11y,
            a11y_tree::{Actions, Node, Role, States},
        };
        let Some(bounds) = self.chrome.more else {
            return;
        };
        out.push((
            load_more_key(),
            None,
            Node {
                role: Role::Button,
                name: LOAD_MORE.into(),
                bounds: a11y::semantic_rect(bounds),
                states: States::FOCUSABLE,
                actions: Actions::PRESS,
                ..Default::default()
            },
        ));
    }

    pub(in crate::app) fn library_more_action(
        &mut self,
        cx: &mut Cx,
        request: &makepad_platform::a11y_tree::ActionRequest,
    ) -> makepad_platform::a11y_tree::ActionResult {
        use makepad_platform::a11y_tree::{ActionResult, Actions};
        if request.action == Actions::PRESS
            && cx.a11y.action_part_key(request.node) == Some(load_more_key())
            && self.chrome.more.is_some()
        {
            self.request_library_page(cx);
            self.area.redraw(cx);
            return ActionResult::Handled;
        }
        ActionResult::Unhandled
    }
}
