use super::{glyph, rect, Gallery};
use makepad_widgets::*;

pub(in crate::app) fn draw_panel(
    cx: &mut Cx2d,
    surface: &mut DrawColor,
    panel: Rect,
    colors: crate::appearance::Palette,
) {
    surface.color = Vec4f::from_u32(colors.outline);
    surface.draw_abs(cx, panel);
    surface.color = Vec4f::from_u32(colors.background);
    surface.draw_abs(
        cx,
        Rect {
            pos: panel.pos + dvec2(1., 1.),
            size: panel.size - dvec2(2., 2.),
        },
    );
}

pub(in crate::app) enum ConfirmButton<'a> {
    Primary(&'a str),
    Destructive(&'a str),
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(in crate::app) enum PromptAction {
    Apply,
    Cancel,
}
impl PromptAction {
    pub(in crate::app) fn clicked(self, actions: &Actions) -> bool {
        actions
            .iter()
            .any(|a| a.downcast_ref::<Self>() == Some(&self))
    }
}

pub(in crate::app) struct Prompt {
    panel: Rect,
    pub(in crate::app) field: Rect,
    cancel: Rect,
    apply: Rect,
    close: Rect,
}
impl Prompt {
    pub(in crate::app) fn new(frame: Rect, adding: bool) -> Self {
        let w = if frame.size.x >= 640. {
            448.
        } else {
            (frame.size.x - 32.).max(0.)
        };
        let pos = frame.pos
            + dvec2(
                (frame.size.x - w) / 2.,
                ((frame.size.y - 168.) / 2.).max(0.),
            );
        let width = if adding { 59. } else { 88. };
        let apply = rect(pos + dvec2(w - 25. - width, 107.), width, 36.);
        Self {
            panel: rect(pos, w, 168.),
            field: rect(pos + dvec2(25., 59.), (w - 50.).max(0.), 32.),
            cancel: rect(apply.pos - dvec2(86., 0.), 78., 36.),
            apply,
            close: rect(pos + dvec2(w - 33., 17.), 16., 16.),
        }
    }
    fn action(&self, point: Vec2d, enabled: bool) -> Option<PromptAction> {
        if self.close.contains(point) || self.cancel.contains(point) || !self.panel.contains(point)
        {
            Some(PromptAction::Cancel)
        } else if enabled && self.apply.contains(point) {
            Some(PromptAction::Apply)
        } else {
            None
        }
    }
}
impl Gallery {
    pub(in crate::app) fn prompt_input(&mut self, cx: &mut Cx, event: &Event) {
        let hit = event.hits(cx, self.area);
        if self.suggestion_gesture(cx, &hit) {
            return;
        }
        if let Hit::FingerUp(e) = hit {
            if !e.is_over
                || !e.device.is_primary_hit()
                || (e.abs - e.abs_start).length() >= crate::app::AXIS_THRESHOLD
            {
                return;
            }
            let p = Prompt::new(self.area.rect(cx), self.bulk.adding == Some(true));
            if self.completion.tap(e.abs) {
                self.area.redraw(cx);
            } else if let Some(action) = p.action(e.abs, self.bulk.can_submit) {
                cx.action(action);
            } else {
                self.completion.dismiss(cx, true);
                self.area.redraw(cx);
            }
        }
    }
    pub(in crate::app) fn draw_prompt(&mut self, cx: &mut Cx2d, frame: Rect, adding: bool) {
        let p = Prompt::new(frame, adding);
        self.surface.color = Vec4f::from_u32(0x00000080);
        self.surface.draw_abs(cx, frame);
        let colors = self.palette();
        draw_panel(cx, &mut self.suggestion_surface, p.panel, colors);
        let previous = (self.prompt_title.color, self.bar_text.color);
        self.prompt_title.color = Vec4f::from_u32(colors.foreground);
        let verb = if adding {
            "Add tags to"
        } else {
            "Remove tags from"
        };
        let title = format!("{verb} {} files", self.selection.ids.len());
        let offset = if frame.size.x < 640. {
            let width = self
                .prompt_title
                .layout(cx, 0., 0., None, false, Align::default(), &title)
                .size_in_lpxs
                .width as f64;
            (p.panel.size.x - width) / 2.
        } else {
            25.
        };
        self.prompt_title
            .draw_abs(cx, p.panel.pos + dvec2(offset, 22.), &title);
        glyph(
            cx,
            &mut self.close_icon,
            p.close.pos,
            16.,
            colors.foreground & 0xffffffb3,
        );
        self.capsule.color = Vec4f::from_u32(colors.muted);
        self.capsule.draw_abs(cx, p.field);
        self.capsule.draw_abs(cx, p.cancel);
        self.bar_text.color = Vec4f::from_u32(colors.foreground);
        self.bar_text
            .draw_abs(cx, p.cancel.pos + dvec2(16., 8.), "Cancel");
        let opacity = if self.bulk.can_submit { 1. } else { 0.5 };
        self.capsule.color = Vec4f::from_u32(colors.primary);
        self.capsule.color.w *= opacity;
        self.capsule.draw_abs(cx, p.apply);
        self.bar_text.color = Vec4f::from_u32(colors.primary_foreground);
        self.bar_text.color.w *= opacity;
        self.bar_text.draw_abs(
            cx,
            p.apply.pos + dvec2(16., 8.),
            if adding { "Add" } else { "Remove" },
        );
        (self.prompt_title.color, self.bar_text.color) = previous;
        self.draw_completions(cx, frame, p.field, true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn disabled_confirmation_never_submits_or_cancels() {
        for width in [320., 390., 1024.] {
            for adding in [true, false] {
                let p = Prompt::new(rect(dvec2(0., 24.), width, 600.), adding);
                let center = p.apply.pos + p.apply.size * 0.5;
                assert_eq!(p.action(center, false), None);
                assert_eq!(p.action(center, true), Some(PromptAction::Apply));
                assert_eq!(
                    p.action(p.cancel.pos + dvec2(10., 10.), true),
                    Some(PromptAction::Cancel)
                );
                assert_eq!(p.action(dvec2(8., 100.), true), Some(PromptAction::Cancel));
                assert_eq!(p.action(p.field.pos + dvec2(8., 8.), true), None);
            }
        }
    }
}

pub(in crate::app) struct Confirmation {
    panel: Rect,
    apply: Rect,
    cancel: Rect,
    body: Rect,
    offset: f64,
    limit: f64,
    drag: Option<(f64, f64)>,
    focus: PromptAction,
    press: Option<(Vec2d, PromptAction)>,
}
impl Confirmation {
    fn new(frame: Rect, width: f64, lines: usize, apply_width: f64) -> Self {
        let narrow = frame.size.x < 640.;
        let content = 20. * lines as f64;
        let fixed = 128. + if narrow { 44. } else { 0. };
        let visible = content.min((frame.size.y - fixed - 32.).max(20.));
        let height = fixed + visible;
        let pos = frame.pos + (frame.size - dvec2(width, height)) * 0.5;
        let bottom = pos + dvec2(25., height - 61.);
        let (apply, cancel) = if narrow {
            (
                rect(bottom - dvec2(0., 44.), width - 50., 36.),
                rect(bottom, width - 50., 36.),
            )
        } else {
            let apply = rect(
                bottom + dvec2(width - 50. - apply_width, 0.),
                apply_width,
                36.,
            );
            (apply, rect(apply.pos - dvec2(86., 0.), 78., 36.))
        };
        Self {
            panel: rect(pos, width, height),
            apply,
            cancel,
            body: rect(pos + dvec2(25., 49.), width - 50., visible),
            offset: 0.,
            limit: content - visible,
            drag: None,
            focus: PromptAction::Apply,
            press: None,
        }
    }
    fn scroll_to(&mut self, offset: f64) {
        self.offset = offset.clamp(0., self.limit);
    }
    fn begin_press(&mut self, point: Vec2d) {
        self.drag =
            (self.body.contains(point) && self.limit > 0.).then_some((point.y, self.offset));
        self.press = self.target(point).map(|target| (point, target));
    }
    fn track_press(&mut self, point: Vec2d) {
        if let Some((start, offset)) = self.drag {
            self.scroll_to(offset + start - point.y);
        }
        if let Some((start, target)) = self.press {
            if (point - start).length() >= crate::app::AXIS_THRESHOLD
                || self.target(point) != Some(target)
            {
                self.press = None;
            }
        }
    }
    fn target(&self, point: Vec2d) -> Option<PromptAction> {
        if self.apply.contains(point) {
            Some(PromptAction::Apply)
        } else if !self.panel.contains(point) || self.cancel.contains(point) {
            Some(PromptAction::Cancel)
        } else {
            None
        }
    }
}
impl Gallery {
    pub(in crate::app) fn confirm_input(&mut self, cx: &mut Cx, event: &Event) {
        use crate::app::settings::shortcuts::{Context, ShortcutAction};
        if let Event::KeyDown(key) = event {
            if !key.is_repeat {
                match self.shortcut_action(key, Context::Dialog) {
                    Some(ShortcutAction::DialogConfirm) => {
                        cx.action(PromptAction::Apply);
                        return;
                    }
                    Some(ShortcutAction::DialogCancel) => {
                        cx.action(PromptAction::Cancel);
                        return;
                    }
                    _ => {}
                }
            }
        }
        let Some(dialog) = self.dialog.as_mut() else {
            return;
        };
        match event {
            Event::Scroll(e) if dialog.panel.contains(e.abs) => {
                dialog.scroll_to(dialog.offset + e.scroll.y);
                e.handled_y.set(true);
                self.area.redraw(cx);
            }
            Event::KeyDown(e)
                if matches!(
                    e.key_code,
                    KeyCode::Home
                        | KeyCode::End
                        | KeyCode::PageUp
                        | KeyCode::PageDown
                        | KeyCode::ArrowUp
                        | KeyCode::ArrowDown
                ) =>
            {
                let offset = match e.key_code {
                    KeyCode::Home => 0.,
                    KeyCode::End => dialog.limit,
                    KeyCode::PageUp => dialog.offset - dialog.body.size.y,
                    KeyCode::PageDown => dialog.offset + dialog.body.size.y,
                    KeyCode::ArrowUp => dialog.offset - 20.,
                    _ => dialog.offset + 20.,
                };
                dialog.scroll_to(offset);
                self.area.redraw(cx);
            }
            Event::KeyDown(e)
                if !e.is_repeat
                    && !e.modifiers.control
                    && !e.modifiers.logo
                    && !e.modifiers.alt =>
            {
                match e.key_code {
                    KeyCode::Space => cx.action(dialog.focus),
                    KeyCode::Tab => {
                        dialog.focus = if dialog.focus == PromptAction::Apply {
                            PromptAction::Cancel
                        } else {
                            PromptAction::Apply
                        };
                        self.area.redraw(cx);
                    }
                    _ => {}
                }
            }
            Event::Pause | Event::FingerCancel(_) => {
                dialog.press = None;
                dialog.drag = None;
            }
            _ => match event.hits(cx, self.area) {
                Hit::FingerDown(e) if e.device.is_primary_hit() => dialog.begin_press(e.abs),
                Hit::FingerMove(e) => {
                    dialog.track_press(e.abs);
                    if dialog.drag.is_some() {
                        self.area.redraw(cx);
                    }
                }
                Hit::FingerUp(e) => {
                    dialog.track_press(e.abs);
                    if dialog.drag.take().is_some() {
                        self.area.redraw(cx);
                    }
                    if let Some((_, action)) = dialog.press.take() {
                        if e.is_over && e.device.is_primary_hit() {
                            cx.action(action);
                        }
                    }
                }
                _ => {}
            },
        }
    }

    pub(in crate::app) fn draw_confirmation(&mut self, cx: &mut Cx2d, frame: Rect) {
        let names = self
            .detail
            .as_ref()
            .and_then(|d| d.removal_names())
            .map(str::to_owned);
        if self.trash.confirm.is_none() && names.is_none() {
            self.surface.color = Vec4f::from_u32(0x00000080);
            self.surface.draw_abs(cx, frame);
            self.empty_text.draw_abs(
                cx,
                frame.pos + frame.size * 0.5 - dvec2(72., 10.),
                "Updating library…",
            );
            return;
        };
        let message = if let Some(change) = self.trash.confirm.as_ref() {
            match (
                change,
                self.detail.as_ref().and_then(|d| self.files.get(d.index)),
            ) {
                (super::super::trash::Change::Delete { enabled, .. }, Some(file)) => {
                    let remote = crate::library_sources::remote_favorites(
                        &file.sources.favorite_providers,
                        self.accounts.sites(),
                    );
                    super::super::trash::viewer_delete_warning(*enabled, &remote)
                }
                _ => change.warning(),
            }
        } else {
            "Remove this tag from this file?".to_string()
        };
        let (title, label) = if names.is_some() {
            ("Remove tag", "Remove")
        } else if self.trash.open {
            ("Empty the trash?", "Empty trash")
        } else if self.detail.is_some() && self.trash.confirm.is_some() {
            ("Delete file", "Delete")
        } else {
            ("Delete files", "Delete")
        };
        self.draw_confirm_message(
            cx,
            frame,
            title,
            &message,
            ConfirmButton::Destructive(label),
            names.as_deref(),
        );
    }

    pub(in crate::app) fn draw_confirm_message(
        &mut self,
        cx: &mut Cx2d,
        frame: Rect,
        title: &str,
        message: &str,
        button: ConfirmButton,
        names: Option<&str>,
    ) {
        let colors = self.palette();
        let (label, fill, ink) = match button {
            ConfirmButton::Primary(label) => (label, colors.primary, colors.primary_foreground),
            ConfirmButton::Destructive(label) => (label, colors.destructive, 0xffffffff),
        };
        self.surface.color = Vec4f::from_u32(0x00000080);
        self.surface.draw_abs(cx, frame);
        let narrow = frame.size.x < 640.;
        let width = if narrow {
            (frame.size.x - 32.).max(51.)
        } else {
            512.
        };
        let measure = |cx: &mut Cx2d, font: &mut DrawText, s: &str| {
            font.layout(cx, 0., 0., None, false, Align::default(), s)
                .size_in_lpxs
                .width as f64
        };
        let lines =
            super::notice_lines(message, width - 50., |s| measure(cx, &mut self.counter, s));
        let aliases = names
            .map(|names| {
                super::notice_lines(names, (width - 74.).max(1.), |s| {
                    measure(cx, &mut self.info_label, s)
                })
            })
            .unwrap_or_default();
        let apply_width = 32. + measure(cx, &mut self.bar_text, label);
        let mut d = Confirmation::new(
            frame,
            width,
            lines.len() + aliases.len() + usize::from(!aliases.is_empty()),
            apply_width,
        );
        if let Some(old) = &self.dialog {
            d.focus = old.focus;
            d.scroll_to(old.offset);
            if old.panel == d.panel {
                d.press = old.press;
                d.drag = old.drag;
            }
        }
        draw_panel(cx, &mut self.suggestion_surface, d.panel, colors);
        let previous = (
            self.prompt_title.color,
            self.counter.color,
            self.info_label.color,
            self.bar_text.color,
        );
        self.prompt_title.color = Vec4f::from_u32(colors.foreground);
        let left = |width_text: f64| {
            if narrow {
                (width - width_text) * 0.5
            } else {
                25.
            }
        };
        let x = left(measure(cx, &mut self.prompt_title, title));
        self.prompt_title
            .draw_abs(cx, d.panel.pos + dvec2(x, 22.), title);
        self.counter.color = Vec4f::from_u32(colors.muted_foreground);
        cx.begin_turtle(
            Walk {
                abs_pos: Some(d.body.pos),
                width: Size::Fixed(d.body.size.x),
                height: Size::Fixed(d.body.size.y),
                ..Default::default()
            },
            Layout::default(),
        );
        let start = d.body.pos.y - d.offset;
        for (i, line) in lines.iter().enumerate() {
            let x = left(measure(cx, &mut self.counter, line));
            self.counter.draw_abs(
                cx,
                dvec2(d.panel.pos.x + x, start + 2. + 20. * i as f64),
                line,
            );
        }
        if !aliases.is_empty() {
            let top = start + 20. * lines.len() as f64 + 4.;
            self.segment.color = Vec4f::from_u32(colors.muted);
            self.segment.draw_abs(
                cx,
                rect(
                    dvec2(d.body.pos.x, top),
                    d.body.size.x,
                    16. + 20. * aliases.len() as f64,
                ),
            );
            self.info_label.color = Vec4f::from_u32(colors.foreground);
            for (i, line) in aliases.iter().enumerate() {
                let y = top + 20. * i as f64 + 10.;
                if y + 20. < d.body.pos.y || y > d.body.pos.y + d.body.size.y {
                    continue;
                }
                let x = if narrow {
                    left(measure(cx, &mut self.info_label, line))
                } else {
                    37.
                };
                self.info_label
                    .draw_abs(cx, dvec2(d.panel.pos.x + x, y), line);
            }
        }
        cx.end_turtle();
        if d.limit > 0. {
            let h = d.body.size.y;
            let thumb = (h * h / (h + d.limit)).max(12.);
            self.capsule.color = Vec4f::from_u32(colors.muted_foreground);
            self.capsule.draw_abs(
                cx,
                rect(
                    d.body.pos + dvec2(d.body.size.x + 6., (h - thumb) * d.offset / d.limit),
                    3.,
                    thumb,
                ),
            );
        }
        for (action, r, text, color, text_color) in [
            (PromptAction::Apply, d.apply, label, fill, ink),
            (
                PromptAction::Cancel,
                d.cancel,
                "Cancel",
                colors.button,
                colors.foreground,
            ),
        ] {
            if d.focus == action {
                self.confirm_button.color = Vec4f::from_u32(colors.ring);
                self.confirm_button.draw_abs(
                    cx,
                    Rect {
                        pos: r.pos - dvec2(3., 3.),
                        size: r.size + dvec2(6., 6.),
                    },
                );
            }
            self.confirm_button.color = Vec4f::from_u32(color);
            self.confirm_button.draw_abs(cx, r);
            self.bar_text.color = Vec4f::from_u32(text_color);
            let x = (r.size.x - measure(cx, &mut self.bar_text, text)) / 2.;
            self.bar_text.draw_abs(cx, r.pos + dvec2(x, 8.), text);
        }
        (
            self.prompt_title.color,
            self.counter.color,
            self.info_label.color,
            self.bar_text.color,
        ) = previous;
        self.dialog = Some(d);
    }
}
#[test]
fn confirmation_only_accepts_taps_inside_the_destructive_button() {
    for width in [320., 390., 640., 1024.] {
        let frame = rect(dvec2(0., 24.), width, 600.);
        let mut d = Confirmation::new(frame, if width < 640. { width - 32. } else { 512. }, 4, 75.);
        assert_eq!(
            d.target(d.apply.pos + d.apply.size * 0.5),
            Some(PromptAction::Apply)
        );
        assert_eq!(
            d.target(d.cancel.pos + d.cancel.size * 0.5),
            Some(PromptAction::Cancel)
        );
        assert_eq!(d.target(d.panel.pos + dvec2(32., 29.)), None);
        assert_eq!(d.target(frame.pos), Some(PromptAction::Cancel));
        let center = d.apply.pos + d.apply.size * 0.5;
        d.begin_press(center);
        d.track_press(center + dvec2(1., 1.));
        assert!(d.press.is_some());
        d.track_press(center + dvec2(24., 0.));
        d.track_press(center);
        assert!(d.press.is_none());
    }
}

#[test]
fn long_confirmation_keeps_both_actions_inside_the_window() {
    for (width, height) in [(320., 480.), (390., 844.), (844., 390.), (1024., 768.)] {
        let frame = rect(dvec2(0., 24.), width, height);
        let mut d = Confirmation::new(frame, (width - 32.).min(512.), 150, 86.);
        d.begin_press(d.body.pos + dvec2(10., 10.));
        d.track_press(d.body.pos - dvec2(0., 5000.));
        assert_eq!(d.offset, d.limit);
        assert!(d.press.is_none());
        d.scroll_to(-20.);
        assert_eq!(d.offset, 0.);
        assert!(d.panel.pos.y >= frame.pos.y);
        for button in [d.apply, d.cancel] {
            assert!(frame.contains(button.pos));
            assert!(frame.contains(button.pos + button.size));
        }
    }
}
