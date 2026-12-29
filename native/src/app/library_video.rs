use super::{chrome, info, play, Gallery};
use makepad_widgets::*;
use std::{collections::HashMap, path::PathBuf};

#[derive(Default)]
pub(super) struct LibraryVideo {
    next_token: u64,
    entries: HashMap<String, Entry>,
    targets: Vec<(String, Controls)>,
    failures: Vec<(String, u64)>,
}

struct Entry {
    token: u64,
    playing: bool,
    player: Option<WidgetRef>,
}

#[derive(Clone, Copy)]
pub(super) struct Controls {
    play: Rect,
    pub(super) row: Option<Rect>,
    seek: Option<Rect>,
    seek_full: Option<Rect>,
    playing: bool,
    position: u128,
    duration: u128,
}

pub(super) enum VideoTap {
    Miss,
    Handled,
    Resolve { id: String, token: u64 },
}

fn rect(pos: DVec2, width: f64, height: f64) -> Rect {
    Rect {
        pos,
        size: dvec2(width, height),
    }
}

fn intersects(a: Rect, b: Rect) -> bool {
    a.pos.x < b.pos.x + b.size.x
        && a.pos.x + a.size.x > b.pos.x
        && a.pos.y < b.pos.y + b.size.y
        && a.pos.y + a.size.y > b.pos.y
}

pub(super) fn grid_owns_input(event: &Event) -> bool {
    matches!(
        event,
        Event::MouseMove(_)
            | Event::MouseDown(_)
            | Event::MouseUp(_)
            | Event::MouseLeave(_)
            | Event::TouchUpdate(_)
            | Event::FingerCancel(_)
            | Event::Scroll(_)
            | Event::KeyDown(_)
            | Event::KeyUp(_)
            | Event::TextInput(_)
            | Event::TextRangeReplace(_)
            | Event::TextCopy(_)
            | Event::TextCut(_)
            | Event::A11yAction(_)
            | Event::BackPressed { .. }
    )
}

fn clipped(bounds: Rect, viewport: Rect) -> Option<Rect> {
    if !intersects(bounds, viewport) {
        return None;
    }
    let pos = dvec2(
        bounds.pos.x.max(viewport.pos.x),
        bounds.pos.y.max(viewport.pos.y),
    );
    let end = bounds.pos + bounds.size;
    let limit = viewport.pos + viewport.size;
    Some(Rect {
        pos,
        size: dvec2(end.x.min(limit.x), end.y.min(limit.y)) - pos,
    })
}

fn controls(
    tile: Rect,
    active: bool,
    playing: bool,
    position: u128,
    duration: u128,
    trailing_width: f64,
) -> Option<Controls> {
    if tile.size.x < 40. || tile.size.y < 40. {
        return None;
    }
    if !active {
        let size = 40f64.min(tile.size.x).min(tile.size.y);
        return Some(Controls {
            play: rect(tile.pos + (tile.size - dvec2(size, size)) * 0.5, size, size),
            row: None,
            seek: None,
            seek_full: None,
            playing: false,
            position: 0,
            duration: 0,
        });
    }
    let height = 24.;
    let row = rect(
        tile.pos + dvec2(8., tile.size.y - height - 8.),
        tile.size.x - 16.,
        height,
    );
    let play = rect(row.pos, 24., 24.);
    let left = row.pos.x + 28.;
    let right = row.pos.x + row.size.x
        - if trailing_width > 0. {
            trailing_width + 4.
        } else {
            0.
        };
    let seek = (right > left).then(|| rect(dvec2(left, row.pos.y), right - left, height));
    Some(Controls {
        play,
        row: Some(row),
        seek,
        seek_full: seek,
        playing,
        position: position.min(duration),
        duration,
    })
}

pub(super) fn grid_player(cx: &mut Cx, looping: bool) -> WidgetRef {
    let widget = cx.with_vm(|vm| {
        let value = script_eval!(vm, {
            use mod.prelude.widgets_internal.*
            use mod.widgets.*
            VideoPlayer {
                show_bg: false
                video +: {
                    is_looping: #(looping)
                    draw_bg +: {
                        pixel: fn() {
                            let sdf = Sdf2d.viewport(self.pos * self.rect_size)
                            sdf.box_y(0.0, 0.0, self.rect_size.x, self.rect_size.y, 8.0, 8.0)
                            sdf.fill(vec4(1.0, 1.0, 1.0, 1.0))
                            let color = self.get_color()
                            return Pal.premul(vec4(color.xyz, color.w * self.opacity * sdf.result.w))
                        }
                    }
                }
            }
        });
        WidgetRef::script_from_value(vm, value)
    });
    if looping {
        let mut video = widget.as_video_player().video(cx);
        script_apply_eval!(cx, video, { use mod.widgets.* fit: VideoFit.Cover });
    }
    widget
}

impl LibraryVideo {
    pub(super) fn begin_frame(&mut self) {
        self.targets.clear();
    }

    pub(super) fn draw(
        &mut self,
        cx: &mut Cx2d,
        tile: Rect,
        viewport: Rect,
        id: &str,
        trailing_width: f64,
    ) -> Option<Controls> {
        if !intersects(tile, viewport) {
            return None;
        }
        let entry = self.entries.get(id);
        let (mut position, mut duration) = (0, 0);
        if let Some(player) = entry.and_then(|entry| entry.player.as_ref()) {
            let video = player.as_video_player().video(cx);
            duration = video.total_duration_ms();
            position = video.current_position_ms();
            cx.begin_turtle(
                Walk {
                    abs_pos: Some(tile.pos),
                    width: Size::Fixed(tile.size.x),
                    height: Size::Fixed(tile.size.y),
                    ..Default::default()
                },
                Layout::default(),
            );
            let _ = player.draw_walk(
                cx,
                &mut Scope::empty(),
                Walk {
                    abs_pos: Some(tile.pos),
                    width: Size::Fixed(tile.size.x),
                    height: Size::Fixed(tile.size.y),
                    ..Default::default()
                },
            );
            cx.end_turtle();
        }
        let control = controls(
            tile,
            entry.is_some(),
            entry.is_some_and(|e| e.playing),
            position,
            duration,
            trailing_width,
        )?;
        self.targets.push((
            id.to_owned(),
            Controls {
                play: clipped(control.play, viewport).unwrap_or_default(),
                seek: control.seek.and_then(|seek| clipped(seek, viewport)),
                ..control
            },
        ));
        Some(control)
    }

    pub(super) fn finish_frame(&mut self, cx: &mut Cx) {
        for (id, entry) in &mut self.entries {
            if entry.playing && !self.targets.iter().any(|(visible, _)| visible == id) {
                entry.playing = false;
                if let Some(player) = &entry.player {
                    player.as_video_player().pause(cx);
                }
            }
        }
    }

    pub(super) fn handle_event(&mut self, cx: &mut Cx, event: &Event) -> bool {
        // The grid owns input. Video's gesture handler otherwise captures the
        // pointer even with its controls disabled.
        if self.entries.is_empty() || grid_owns_input(event) {
            return !self.failures.is_empty();
        }
        let failures = &mut self.failures;
        self.entries.retain(|id, entry| {
            if let Some(player) = &entry.player {
                player.handle_event(cx, event, &mut Scope::empty());
                let player = player.as_video_player();
                if player.video(cx).last_error().is_some() {
                    player.stop(cx);
                    failures.push((id.clone(), entry.token));
                    return false;
                }
                entry.playing = player.is_playing();
            }
            true
        });
        !self.failures.is_empty()
            || matches!(
                event,
                Event::VideoTextureUpdated(_) | Event::VideoPlaybackPrepared(_)
            )
    }

    pub(super) fn take_failures(&mut self) -> Vec<(String, u64)> {
        std::mem::take(&mut self.failures)
    }

    pub(super) fn has_entry(&self, id: &str) -> bool {
        self.entries.contains_key(id)
    }

    pub(super) fn id_for_token(&self, token: u64) -> Option<&str> {
        self.entries
            .iter()
            .find_map(|(id, entry)| (entry.token == token).then_some(id.as_str()))
    }

    pub(super) fn play_control(&self, id: &str) -> Option<(Rect, bool, bool)> {
        self.targets
            .iter()
            .find(|(target, _)| target == id)
            .map(|(_, c)| (c.play, c.row.is_some(), c.playing))
    }

    pub(super) fn seek_control(&self, id: &str) -> Option<(Rect, u128, u128)> {
        self.targets
            .iter()
            .find(|(target, _)| target == id)
            .and_then(|(_, c)| {
                (c.duration > 0)
                    .then_some(c.seek)
                    .flatten()
                    .map(|bounds| (bounds, c.position, c.duration))
            })
    }

    pub(super) fn seek_to(&mut self, cx: &mut Cx, id: &str, fraction: f64) -> bool {
        if !fraction.is_finite() {
            return false;
        }
        let Some(player) = self.entries.get(id).and_then(|entry| entry.player.as_ref()) else {
            return false;
        };
        let player = player.as_video_player();
        let duration = player.video(cx).total_duration_ms();
        if duration == 0 {
            return false;
        }
        player.seek(cx, fraction.clamp(0., 1.) * duration as f64 / 1000.);
        true
    }

    pub(super) fn seek_key(&mut self, cx: &mut Cx, id: &str, key: KeyCode) -> bool {
        let Some((_, position, duration)) = self.seek_control(id) else {
            return false;
        };
        let start = position as f64 / duration as f64;
        let progress = match key {
            KeyCode::ArrowLeft | KeyCode::ArrowDown => start - 0.01,
            KeyCode::ArrowRight | KeyCode::ArrowUp => start + 0.01,
            KeyCode::Home => 0.,
            KeyCode::End => 1.,
            _ => return false,
        };
        self.seek_to(cx, id, progress)
    }

    pub(super) fn seek_action(
        &mut self,
        cx: &mut Cx,
        id: &str,
        request: &makepad_platform::a11y_tree::ActionRequest,
    ) -> bool {
        use makepad_platform::a11y_tree::{ActionArg, Actions};
        let Some((_, position, duration)) = self.seek_control(id) else {
            return false;
        };
        let start = position as f64 / duration as f64;
        let progress = match (request.action, &request.arg) {
            (Actions::SET_VALUE, ActionArg::Number(seconds)) => *seconds * 1000. / duration as f64,
            (Actions::INCREMENT, _) => start + 0.01,
            (Actions::DECREMENT, _) => start - 0.01,
            _ => return false,
        };
        self.seek_to(cx, id, progress)
    }

    pub(super) fn tap(&mut self, cx: &mut Cx, start: DVec2, end: DVec2) -> VideoTap {
        if self.seek(cx, start, end) {
            return VideoTap::Handled;
        }
        let Some(id) = self.targets.iter().find_map(|(id, c)| {
            (c.play.size.x > 0.
                && c.play.size.y > 0.
                && c.play.contains(start)
                && c.play.contains(end))
            .then(|| id.clone())
        }) else {
            return VideoTap::Miss;
        };
        if let Some(entry) = self.entries.get_mut(&id) {
            entry.playing = !entry.playing;
            if let Some(player) = &entry.player {
                let player = player.as_video_player();
                if entry.playing {
                    player.play(cx);
                } else {
                    player.pause(cx);
                }
            }
            return VideoTap::Handled;
        }
        self.next_token = self
            .next_token
            .checked_add(1)
            .expect("Video token overflow");
        let token = self.next_token;
        self.entries.insert(
            id.clone(),
            Entry {
                token,
                playing: true,
                player: None,
            },
        );
        VideoTap::Resolve { id, token }
    }

    pub(super) fn seek(&mut self, cx: &mut Cx, start: DVec2, end: DVec2) -> bool {
        let Some((id, bounds)) = self.targets.iter().find_map(|(id, c)| {
            c.seek
                .filter(|r| r.contains(start))
                .and(c.seek_full)
                .map(|r| (id.clone(), r))
        }) else {
            return false;
        };
        let fraction = ((end.x - bounds.pos.x - 10.) / (bounds.size.x - 20.).max(1.)).clamp(0., 1.);
        self.seek_to(cx, &id, fraction);
        true
    }

    pub(super) fn reply(
        &mut self,
        cx: &mut Cx,
        id: &str,
        token: u64,
        result: Result<PathBuf, String>,
    ) -> bool {
        let Some(entry) = self
            .entries
            .get_mut(id)
            .filter(|entry| entry.token == token)
        else {
            return false;
        };
        let Ok(path) = result else {
            self.entries.remove(id);
            return true;
        };
        let widget = grid_player(cx, false);
        let player = widget.as_video_player();
        player.set_muted(cx, true);
        player.set_controls_enabled(cx, false);
        play(cx, player.clone(), &path);
        if !entry.playing {
            player.pause(cx);
        }
        entry.player = Some(widget);
        true
    }

    pub(super) fn clear(&mut self, cx: &mut Cx) -> Vec<(String, u64)> {
        self.targets.clear();
        let mut releases = self.take_failures();
        releases.extend(self.entries.drain().map(|(id, entry)| {
            if let Some(player) = entry.player {
                player.as_video_player().stop(cx);
            }
            (id, entry.token)
        }));
        releases
    }

    pub(super) fn retain<'a>(
        &mut self,
        cx: &mut Cx,
        keep: impl Iterator<Item = &'a str>,
    ) -> Vec<(String, u64)> {
        if self.entries.is_empty() {
            return Vec::new();
        }
        let keep: std::collections::HashSet<_> = keep.collect();
        let mut releases = Vec::new();
        self.entries.retain(|id, entry| {
            if keep.contains(id.as_str()) {
                return true;
            }
            if let Some(player) = &entry.player {
                player.as_video_player().stop(cx);
            }
            releases.push((id.clone(), entry.token));
            false
        });
        releases
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn token_lookup_only_returns_the_matching_live_session() {
        let mut videos = LibraryVideo::default();
        videos.entries.insert(
            "site:7".into(),
            Entry {
                token: 42,
                playing: false,
                player: None,
            },
        );
        assert!(videos.has_entry("site:7"));
        assert_eq!(videos.id_for_token(42), Some("site:7"));
        assert_eq!(videos.id_for_token(41), None);
        videos.entries.remove("site:7");
        assert!(!videos.has_entry("site:7"));
        assert_eq!(videos.id_for_token(42), None);
    }

    #[test]
    fn grid_owns_back_but_player_receives_lifecycle_events() {
        assert!(grid_owns_input(&Event::BackPressed {
            handled: Default::default(),
        }));
        assert!(!grid_owns_input(&Event::Pause));
        assert!(!grid_owns_input(&Event::Resume));
    }

    #[test]
    fn controls_keep_seek_clear_of_the_star_and_clip_to_the_viewport() {
        let tile = rect(dvec2(10., 20.), 200., 100.);
        let idle = controls(tile, false, false, 0, 0, 32.).unwrap();
        assert!(idle.row.is_none() && idle.seek.is_none());
        let active = controls(tile, true, true, 1500, 1000, 32.).unwrap();
        let seek = active.seek.unwrap();
        assert!(seek.pos.x + seek.size.x <= 210. - 44.);
        assert_eq!(active.position, 1000);
        let viewport = rect(dvec2(20., 100.), 100., 40.);
        let visible = clipped(seek, viewport).unwrap();
        assert_eq!(visible.pos, dvec2(46., 100.));
        assert_eq!(visible.size, dvec2(74., 12.));
        assert!(clipped(idle.play, viewport).is_none());
        assert!(controls(rect(dvec2(0., 0.), 30., 80.), false, false, 0, 0, 0.).is_none());
    }
}

impl Gallery {
    pub(super) fn draw_library_video(&mut self, cx: &mut Cx2d, tile: Rect, index: usize) -> bool {
        let star_width = self.library_star_width(cx, index);
        let id = &self.files[index].id;
        if self.library_video.has_entry(id) {
            self.surface.color = Vec4f::from_u32(self.palette().page);
            self.surface.draw_abs(cx, tile);
        }
        let Some(control) = self
            .library_video
            .draw(cx, tile, self.viewport, id, star_width)
        else {
            return false;
        };
        if control.row.is_none() {
            if let Some(duration) = self.files[index]
                .duration_ms
                .and_then(info::format_duration)
            {
                let old_size = self.empty_label.text_style.font_size;
                let old_color = self.empty_label.color;
                self.empty_label.text_style.font_size = 9.;
                let width = super::tags::measure(cx, &mut self.empty_label, &duration) + 16.;
                if width + 16. <= tile.size.x {
                    let bounds = rect(tile.pos + dvec2(8., tile.size.y - 28.), width, 20.);
                    let colors = self.palette();
                    self.pill(cx, bounds, colors.tile_control());
                    self.empty_label.color = Vec4f::from_u32(colors.foreground);
                    self.empty_label
                        .draw_abs(cx, bounds.pos + dvec2(8., 2.), &duration);
                }
                self.empty_label.color = old_color;
                self.empty_label.text_style.font_size = old_size;
            }
        }
        self.draw_grid_video_controls(cx, control);
        control.row.is_some()
    }

    pub(super) fn draw_grid_video_controls(&mut self, cx: &mut Cx2d, control: Controls) {
        let colors = self.palette();
        let surface = colors.tile_control();
        let ink = colors.foreground;
        self.pill(cx, control.play, surface);
        if control.playing {
            let center = control.play.pos + control.play.size * 0.5;
            self.pill(cx, rect(center + dvec2(-5., -6.), 3., 12.), ink);
            self.pill(cx, rect(center + dvec2(2., -6.), 3., 12.), ink);
        } else {
            let size = if control.row.is_some() { 12. } else { 22. };
            chrome::glyph(
                cx,
                &mut self.pool_play_icon,
                control.play.pos + (control.play.size - dvec2(size, size)) * 0.5,
                size,
                ink,
            );
        }
        if let Some(seek) = control.seek {
            self.pill(cx, seek, surface);
            let track = rect(
                seek.pos + dvec2(10., seek.size.y * 0.5 - 2.),
                (seek.size.x - 20.).max(0.),
                4.,
            );
            self.pill(cx, track, ink & 0xffffff00 | 0x33);
            let progress = if control.duration > 0 {
                control.position as f64 / control.duration as f64
            } else {
                0.
            };
            if progress > 0. {
                self.pill(
                    cx,
                    rect(track.pos, track.size.x * progress, track.size.y),
                    ink,
                );
            }
            self.pill(
                cx,
                rect(
                    track.pos + dvec2(track.size.x * progress - 5., -3.),
                    10.,
                    10.,
                ),
                ink,
            );
        }
    }
}
