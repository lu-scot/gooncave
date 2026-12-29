use super::comments::{text_measure, Flow, Target, TextActions};
use super::*;

const FOLD: f64 = 64. * 16.;
const LINE: f64 = 20.;
const MISSING: &str = "The uploader's description could not be read from the site. The site may be busy or offline, or your account on it may need a new key in Accounts.";

#[derive(Default)]
pub(super) struct Description {
    pub(super) failed: bool,
    pub(super) retrying: bool,
    actions: TextActions,
}

impl Description {
    pub(super) fn hit_at(&self, point: Vec2d) -> bool {
        self.actions.hit_at(point)
    }

    pub(super) fn tap(&mut self, cx: &mut Cx, point: Vec2d) -> bool {
        self.actions.tap(cx, point)
    }

    pub(super) fn draw(
        &mut self,
        g: &mut Gallery,
        cx: &mut Cx2d,
        left: f64,
        y: f64,
        width: f64,
        index: usize,
    ) -> f64 {
        self.actions.targets.clear();
        let post = &mut g.explore.posts[index];
        if post.title.is_none() && post.description.is_none() && !self.failed {
            return y;
        }
        // Drawing borrows Gallery for its fonts, so hold the post's text without copying it.
        let (title, description) = (post.title.take(), post.description.take());
        let bottom = self.draw_section(
            g,
            cx,
            left,
            y,
            width,
            title.as_deref(),
            description.as_deref(),
        );
        let post = &mut g.explore.posts[index];
        post.title = title;
        post.description = description;
        if bottom > y {
            next_section(g, cx, left, bottom, width)
        } else {
            y
        }
    }

    fn draw_section(
        &mut self,
        g: &mut Gallery,
        cx: &mut Cx2d,
        left: f64,
        mut y: f64,
        width: f64,
        title: Option<&str>,
        description: Option<&str>,
    ) -> f64 {
        let title = title.filter(|text| !text.trim().is_empty());
        let description = description.filter(|text| !text.trim().is_empty());
        if title.is_none() && description.is_none() && !self.failed {
            return y;
        }
        y = section_title(g, cx, left, y, "DESCRIPTION");
        if title.is_none() && description.is_none() {
            return self.draw_retry(g, cx, left, y, width);
        }
        if let Some(title) = title {
            g.info_label.color = Vec4f::from_u32(g.palette().foreground);
            let lines = chrome::notice_lines(title, width, |line| {
                tags::measure(cx, &mut g.info_label, line)
            });
            for line in lines {
                g.info_label.draw_abs(cx, dvec2(left, y), line);
                y += LINE;
            }
            if description.is_some() {
                y += 8.;
            }
        }
        let Some(text) = description else {
            return y + 16.;
        };
        let width = text_measure(g, cx, width);
        let mut flow = Flow::new(left, y, width, self.actions.limit(y, FOLD));
        flow.markdown(g, cx, text, 0, &self.actions.revealed);
        self.actions.draw_folded(g, cx, flow, y, FOLD)
    }

    fn draw_retry(&mut self, g: &mut Gallery, cx: &mut Cx2d, left: f64, y: f64, width: f64) -> f64 {
        let (bottom, retry) = draw_missing_description(g, cx, left, y, width, self.retrying);
        if let Some(bounds) = retry {
            self.actions.targets.push((bounds, Target::Retry));
        }
        bottom
    }
}

pub(in crate::app) fn draw_missing_description(
    g: &mut Gallery,
    cx: &mut Cx2d,
    left: f64,
    mut y: f64,
    width: f64,
    retrying: bool,
) -> (f64, Option<Rect>) {
    let message = if g.offline {
        "The uploader's description comes from the site, so it loads when you reconnect."
    } else {
        MISSING
    };
    g.info_value.color = Vec4f::from_u32(g.palette().muted_foreground);
    let lines = chrome::notice_lines(message, width.max(1.), |line| {
        tags::measure(cx, &mut g.info_value, line)
    });
    for line in lines {
        g.info_value.draw_abs(cx, dvec2(left, y), line);
        y += LINE;
    }
    if g.offline {
        return (y + 16., None);
    }
    let label = if retrying {
        "Loading the description…"
    } else {
        "Load the description"
    };
    let bounds = within(
        dvec2(left, y + 4.),
        (tags::measure(cx, &mut g.empty_label, label) + 12.).min(width),
        32.,
    );
    let old_color = g.empty_label.color;
    g.empty_label.color = Vec4f::from_u32(if retrying {
        g.palette().muted_foreground
    } else {
        g.palette().primary
    });
    g.empty_label
        .draw_abs(cx, bounds.pos + dvec2(0., 8.), label);
    g.empty_label.color = old_color;
    (
        bounds.pos.y + bounds.size.y + 16.,
        (!retrying).then_some(bounds),
    )
}

// Related posts and descriptions share the original detail heading spacing. Their trailing
// divider only appears once, including when either block is the first section under the image.
pub(super) fn section_title(g: &mut Gallery, cx: &mut Cx2d, left: f64, y: f64, title: &str) -> f64 {
    g.info_title.draw_abs(cx, dvec2(left, y), title);
    y + 34.4
}

pub(super) fn next_section(g: &mut Gallery, cx: &mut Cx2d, left: f64, y: f64, width: f64) -> f64 {
    g.surface.color = Vec4f::from_u32(g.palette().outline);
    g.surface.draw_abs(cx, within(dvec2(left, y), width, 1.));
    y + 17.
}
