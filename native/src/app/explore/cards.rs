use super::*;
use makepad_widgets::shader::draw_text::TextOverflow;

const DARK: u32 = 0x2e2e2e9e;
const GOLD: u32 = 0xffc87cff;
const INK: u32 = 0x634000ff;
const WHITE: u32 = 0xffffffff;
const REASONS_WIDTH: f64 = 160.;
const REASONS_HEIGHT: f64 = 22.;

#[derive(Clone, Copy)]
pub(super) enum Action {
    Favorite,
    Upvote,
}

fn chip(pos: Vec2d, width: f64) -> Rect {
    Rect {
        pos,
        size: dvec2(width, 24.),
    }
}

impl Gallery {
    pub(super) fn draw_card_actions(&mut self, cx: &mut Cx2d, bounds: Rect, index: usize) {
        if bounds.size.y < 32. || bounds.size.x < 40. {
            return;
        }
        let post = &self.explore.posts[index];
        let local = post.site_id == "library";
        let site = self.explore.sites.iter().find(|s| s.id == post.site_id);
        let can_vote = site.is_some_and(|s| s.enabled && s.can_vote);
        let logo = site.and_then(|s| Self::account_logo_index(&s.base_url));
        let allowed = self.explore.can_favorite(post);
        let (favorite, voted, score) = (post.favorited, post.voted == Some(1), post.score);
        if self.explore.subscriptions() {
            if let Some(reasons) = self
                .explore
                .reasons
                .get(&(post.site_id.clone(), post.remote_id.clone()))
                .filter(|reasons| !reasons.is_empty())
                .map(|reasons| reasons.join(", "))
            {
                self.draw_card_reasons(cx, bounds, &reasons);
            }
        }
        let badge = chip(bounds.pos + dvec2(8., 8.), 24.);
        self.pill(cx, badge, DARK);
        let icon_pos = badge.pos + dvec2(4., 4.);
        if local {
            chrome::glyph(cx, &mut self.image_icon, icon_pos, 16., 0xffffffb3);
        } else {
            self.draw_account_logo_with_ink(
                cx,
                logo,
                Rect {
                    pos: icon_pos,
                    size: dvec2(16., 16.),
                },
                0xffffffb3,
            );
        }
        if local {
            return;
        }
        let heart = chip(bounds.pos + bounds.size - dvec2(32., 32.), 24.);
        self.explore.actions.push((heart, index, Action::Favorite));
        self.pill(
            cx,
            heart,
            if favorite {
                GOLD
            } else if allowed {
                DARK
            } else {
                0x2e2e2e5f
            },
        );
        let icon = if favorite {
            &mut self.explore_filled_heart_icon
        } else {
            &mut self.account_heart_icon
        };
        chrome::glyph(
            cx,
            icon,
            heart.pos + dvec2(4., 4.),
            16.,
            if favorite {
                INK
            } else if allowed {
                WHITE
            } else {
                0xffffff99
            },
        );
        if !can_vote && score.is_none() {
            return;
        }
        let label = score.map_or_else(|| "—".into(), |score| score.to_string());
        let width =
            tags::measure(cx, &mut self.empty_label, &label) + if can_vote { 30. } else { 16. };
        let vote = chip(heart.pos - dvec2(4. + width, 0.), width);
        if vote.pos.x < bounds.pos.x + 8. {
            return;
        }
        let voted = can_vote && voted;
        let color = if voted { INK } else { WHITE };
        self.pill(cx, vote, if voted { GOLD } else { DARK });
        if can_vote {
            self.explore.actions.push((vote, index, Action::Upvote));
            let icon = if voted {
                &mut self.explore_vote_up_filled_icon
            } else {
                &mut self.explore_vote_up_icon
            };
            chrome::glyph(cx, icon, vote.pos + dvec2(8., 6.), 12., color);
        }
        let old = self.empty_label.color;
        self.empty_label.color = Vec4f::from_u32(color);
        self.empty_label.draw_abs(
            cx,
            vote.pos + dvec2(if can_vote { 22. } else { 8. }, 4.),
            &label,
        );
        self.empty_label.color = old;
    }

    fn draw_card_reasons(&mut self, cx: &mut Cx2d, tile: Rect, label: &str) {
        let inset = 8.;
        let padding = 8.;
        let max_width = REASONS_WIDTH.min(tile.size.x - 2. * inset) - 2. * padding;
        let old_overflow = self.empty_label.text_overflow;
        self.empty_label.text_overflow = TextOverflow::Ellipsis;
        let laidout = self.empty_label.layout(
            cx,
            0.,
            0.,
            Some(max_width as f32),
            false,
            Align::default(),
            label,
        );
        self.empty_label.text_overflow = old_overflow;
        if laidout.rows.is_empty() {
            return;
        }
        let text_width = (laidout.size_in_lpxs.width as f64).min(max_width);
        let width = text_width + 2. * padding;
        let pos = tile.pos + dvec2(tile.size.x - inset - width, inset);
        self.pill(
            cx,
            Rect {
                pos,
                size: dvec2(width, REASONS_HEIGHT),
            },
            DARK,
        );
        let old_color = self.empty_label.color;
        self.empty_label.color = Vec4f::from_u32(WHITE);
        self.empty_label.draw_walk_laidout(
            cx,
            Walk {
                abs_pos: Some(pos + dvec2(padding, 3.)),
                width: Size::Fixed(text_width),
                ..Default::default()
            },
            &laidout,
        );
        self.empty_label.color = old_color;
    }
}
