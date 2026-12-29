use super::*;
use crate::app::accounts::list::{content, Face};
use crate::app::chrome::prompt::PromptAction;
use crate::app::{chrome, tags};
use gooncave_core::{
    MatchingAction, MatchingChoice, MatchingCounts, MatchingImages, MatchingPreview, MatchingResult,
};

const WIDTH_GAP: f64 = 4.;
const CARD_HEIGHT: f64 = 80.;
const WATCH_RUNNING: f64 = 0.8;
const WATCH_IDLE: f64 = 30.;
const NOTE: &str = "Thumbnails let this device match pictures it doesn't keep, but similar pictures can be taken for copies.";
const KEEP_ALL: &str = "This device keeps every file, so it compares the originals instead.";
const THUMBNAIL_WARNING: &str = "Thumbnails are small, so two different pictures can be taken for copies. Pictures matched this way are stacked in the Library, but the option below never deletes them or changes their favorites.";

impl ChoiceRows {
    const ITEMS: [(MatchingChoice, &'static str, &'static str); 3] = [
        (MatchingChoice::Off, "Do nothing", ""),
        (
            MatchingChoice::FavoriteAll,
            "Keep every favorite",
            "Favorite it on every site, keep one file",
        ),
        (
            MatchingChoice::PreferredOnly,
            "Keep chosen sites only",
            "Unfavorite it elsewhere",
        ),
    ];
}
struct ChoiceRows;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Action {
    Back,
    Navigate(usize),
    Choose(MatchingChoice),
    Provider(usize),
    SaveSites,
    Thumbnails,
    Retry,
    Reload,
    Accounts,
    Sync,
}

enum Confirm {
    Policy(MatchingPreview),
    Thumbnails,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Pending {
    Load,
    Status,
    Preview,
    Save,
    Retry,
}

#[derive(Default)]
pub(in crate::app) struct Matching {
    pub(in crate::app) open: bool,
    token: usize,
    data: Option<Box<MatchingImages>>,
    draft: Option<MatchingChoice>,
    chosen: Option<Vec<String>>,
    pending: Option<Pending>,
    confirm: Option<Confirm>,
    error: Option<String>,
    timer: Option<Timer>,
    paused: bool,
    actions: Vec<(Rect, Action)>,
    focus: Option<usize>,
    scroll: f64,
    overflow: f64,
    drag: Option<f64>,
}

impl Matching {
    fn choice(&self) -> MatchingChoice {
        self.draft
            .or_else(|| self.data.as_ref().map(|settings| settings.choice))
            .unwrap_or_default()
    }

    fn sites(&self) -> &[String] {
        self.chosen
            .as_deref()
            .or_else(|| {
                self.data
                    .as_ref()
                    .map(|settings| settings.preferred.as_slice())
            })
            .unwrap_or_default()
    }

    fn sites_unsaved(&self) -> bool {
        self.data.as_ref().is_some_and(|settings| {
            settings.choice != MatchingChoice::PreferredOnly
                || self.sites().len() != settings.preferred.len()
                || self
                    .sites()
                    .iter()
                    .any(|key| !settings.preferred.contains(key))
        })
    }

    fn dismiss_draft(&mut self) {
        self.draft = None;
        self.chosen = None;
    }

    fn busy(&self) -> bool {
        self.pending
            .is_some_and(|pending| pending != Pending::Status)
    }

    fn polling(&self) -> Option<f64> {
        if self.paused {
            return None;
        }
        let data = self.data.as_ref()?;
        if data.status.running {
            Some(WATCH_RUNNING)
        } else if data.choice != MatchingChoice::Off {
            Some(WATCH_IDLE)
        } else {
            None
        }
    }

    fn scroll_by(&mut self, delta: f64) {
        self.scroll = (self.scroll + delta).clamp(0., self.overflow);
    }
}

fn loss_message(counts: &MatchingCounts) -> Option<String> {
    let count = |n, noun| format!("{n} {noun}{}", if n == 1 { "" } else { "s" });
    let mut losses = Vec::new();
    if counts.removed > 0 {
        losses.push(format!(
            "removes {} on the sites you did not choose",
            count(counts.removed, "favorite")
        ));
    }
    if counts.deleted > 0 {
        losses.push(format!(
            "deletes {}, keeping one file for each picture",
            count(counts.deleted, "extra file")
        ));
    }
    (!losses.is_empty()).then(|| format!("GoonCave {}.", losses.join(" and ")))
}

impl Gallery {
    pub(super) fn open_matching(&mut self, cx: &mut Cx) {
        let token = self.settings.matching.token.wrapping_add(1);
        self.settings.matching = Matching {
            open: true,
            token,
            ..Default::default()
        };
        self.matching_job(cx, Pending::Load, MatchingAction::Load);
        self.area.redraw(cx);
    }

    pub(super) fn close_matching(&mut self, cx: &mut Cx) {
        let panel = &mut self.settings.matching;
        if let Some(timer) = panel.timer.take() {
            cx.stop_timer(timer);
        }
        panel.open = false;
        self.dialog = None;
        cx.set_key_focus(self.area);
        self.area.redraw(cx);
    }

    fn matching_job(&mut self, cx: &mut Cx, status: Pending, action: MatchingAction) {
        let panel = &mut self.settings.matching;
        if let Some(timer) = panel.timer.take() {
            cx.stop_timer(timer);
        }
        panel.token = panel.token.wrapping_add(1);
        panel.pending = Some(status);
        if status != Pending::Status {
            panel.error = None;
        }
        let token = panel.token;
        self.request(cx, Request::MatchingImages(token, action));
    }

    pub(in crate::app) fn matching_reply(
        &mut self,
        cx: &mut Cx,
        token: usize,
        result: Result<MatchingResult, String>,
    ) {
        let panel = &mut self.settings.matching;
        if !panel.open || panel.token != token {
            return;
        }
        let pending = panel.pending.take();
        match result {
            Ok(MatchingResult::Loaded(data)) => {
                panel.data = Some(Box::new(data));
                panel.dismiss_draft();
            }
            Ok(MatchingResult::Status(status)) => {
                if let Some(data) = &mut panel.data {
                    data.status = status;
                }
            }
            Ok(MatchingResult::Preview(preview)) => {
                if loss_message(&preview.counts).is_some() {
                    panel.confirm = Some(Confirm::Policy(preview));
                } else {
                    self.matching_job(
                        cx,
                        Pending::Save,
                        MatchingAction::Confirm {
                            id: preview.id,
                            approved_losses: false,
                        },
                    );
                    return;
                }
            }
            Err(error) if pending == Some(Pending::Status) => {
                eprintln!("[developer] Could not read the matching images status: {error}");
            }
            Err(error) => {
                panel.error = Some(error);
            }
        }
        self.matching_schedule(cx);
        self.area.redraw(cx);
    }

    fn matching_schedule(&mut self, cx: &mut Cx) {
        let panel = &mut self.settings.matching;
        if panel.pending.is_none() && panel.timer.is_none() {
            panel.timer = panel.polling().map(|period| cx.start_timeout(period));
        }
    }

    pub(super) fn matching_timer(&mut self, cx: &mut Cx, event: &Event) {
        let panel = &mut self.settings.matching;
        match event {
            Event::Pause => {
                panel.paused = true;
                if let Some(timer) = panel.timer.take() {
                    cx.stop_timer(timer);
                }
            }
            Event::Resume => {
                panel.paused = false;
                self.matching_schedule(cx);
            }
            _ if panel
                .timer
                .is_some_and(|timer| timer.is_event(event).is_some()) =>
            {
                panel.timer = None;
                self.matching_job(cx, Pending::Status, MatchingAction::Status);
            }
            _ => {}
        }
    }

    fn matching_action(&mut self, cx: &mut Cx, action: Action) {
        use super::root::Action as RootAction;
        let panel = &mut self.settings.matching;
        if panel.busy() && !matches!(action, Action::Back | Action::Navigate(_)) {
            return;
        }
        match action {
            Action::Back if !matches!(panel.pending, Some(Pending::Save | Pending::Retry)) => {
                self.close_matching(cx)
            }
            Action::Navigate(i)
                if !matches!(panel.pending, Some(Pending::Save | Pending::Retry)) =>
            {
                self.close_matching(cx);
                cx.action(RootAction::Navigate(i));
            }
            Action::Choose(choice) if choice != panel.choice() => {
                panel.error = None;
                panel.draft = Some(choice);
                match choice {
                    MatchingChoice::Off => {
                        self.matching_job(cx, Pending::Save, MatchingAction::Disable)
                    }
                    MatchingChoice::FavoriteAll => self.matching_job(
                        cx,
                        Pending::Preview,
                        MatchingAction::Preview(choice, Vec::new()),
                    ),
                    MatchingChoice::PreferredOnly => {}
                }
            }
            Action::Provider(index) => {
                let Some(provider) = panel
                    .data
                    .as_ref()
                    .and_then(|data| data.providers.get(index))
                else {
                    return;
                };
                let mut selected = panel.sites().to_vec();
                if let Some(at) = selected.iter().position(|key| key == &provider.key) {
                    selected.remove(at);
                } else {
                    selected.push(provider.key.clone());
                }
                panel.chosen = Some(selected);
            }
            Action::SaveSites if !panel.sites().is_empty() && panel.sites_unsaved() => {
                let selected = panel.sites().to_vec();
                self.matching_job(
                    cx,
                    Pending::Preview,
                    MatchingAction::Preview(MatchingChoice::PreferredOnly, selected),
                );
            }
            Action::Thumbnails => {
                let Some(data) = panel.data.as_ref().filter(|data| !data.keep_all) else {
                    return;
                };
                if data.thumbnails {
                    self.matching_job(cx, Pending::Save, MatchingAction::Thumbnails(false));
                } else {
                    panel.confirm = Some(Confirm::Thumbnails);
                }
            }
            Action::Retry => self.matching_job(cx, Pending::Retry, MatchingAction::Retry),
            Action::Reload => self.matching_job(cx, Pending::Load, MatchingAction::Load),
            Action::Accounts => {
                self.close_matching(cx);
                cx.action(RootAction::Accounts);
            }
            Action::Sync => cx.action(RootAction::Backup),
            _ => {}
        }
    }

    pub(in crate::app) fn settings_matching_input(&mut self, cx: &mut Cx, event: &Event) {
        let panel = &mut self.settings.matching;
        let escape = super::super::dismiss_requested(event);
        if panel.confirm.is_some() {
            let yes =
                matches!(event, Event::Actions(actions) if PromptAction::Apply.clicked(actions));
            let no = escape
                || matches!(event, Event::Actions(actions) if PromptAction::Cancel.clicked(actions));
            if yes || no {
                self.dialog = None;
                if let Some(confirm) = panel.confirm.take() {
                    if no {
                        panel.dismiss_draft();
                    } else {
                        let action = match confirm {
                            Confirm::Policy(preview) => MatchingAction::Confirm {
                                id: preview.id,
                                approved_losses: true,
                            },
                            Confirm::Thumbnails => MatchingAction::Thumbnails(true),
                        };
                        self.matching_job(cx, Pending::Save, action);
                    }
                }
                self.area.redraw(cx);
            } else {
                self.confirm_input(cx, event);
            }
            return;
        }
        if escape {
            self.matching_action(cx, Action::Back);
            return;
        }
        match event {
            Event::Scroll(e) => {
                panel.scroll_by(e.scroll.y);
                e.handled_y.set(true);
            }
            Event::KeyDown(e) if e.key_code == KeyCode::Tab => {
                let n = panel.actions.len();
                if n != 0 {
                    panel.focus = Some(match panel.focus {
                        Some(i) if e.modifiers.shift => (i + n - 1) % n,
                        Some(i) => (i + 1) % n,
                        None if e.modifiers.shift => n - 1,
                        None => 0,
                    });
                }
            }
            Event::KeyDown(e)
                if !e.is_repeat
                    && matches!(
                        e.key_code,
                        KeyCode::ReturnKey | KeyCode::NumpadEnter | KeyCode::Space
                    ) =>
            {
                if let Some(&(_, action)) = panel.focus.and_then(|i| panel.actions.get(i)) {
                    self.matching_action(cx, action);
                }
            }
            Event::FingerCancel(_) => panel.drag = None,
            _ => match event.hits(cx, self.area) {
                Hit::FingerDown(e) if e.device.is_primary_hit() => {
                    panel.focus = None;
                    panel.drag = Some(e.abs.y);
                }
                Hit::FingerMove(e)
                    if e.device.is_touch() && e.move_distance() >= super::super::AXIS_THRESHOLD =>
                {
                    if let Some(last) = panel.drag.replace(e.abs.y) {
                        panel.scroll_by(last - e.abs.y);
                    }
                }
                Hit::FingerUp(e) => {
                    panel.drag = None;
                    if !e.cancelled
                        && e.device.is_primary_hit()
                        && e.is_over
                        && (e.abs - e.abs_start).length() < super::super::AXIS_THRESHOLD
                    {
                        if let Some(&(_, action)) = panel
                            .actions
                            .iter()
                            .find(|(rect, _)| rect.contains(e.abs) && rect.contains(e.abs_start))
                        {
                            self.matching_action(cx, action);
                        }
                    }
                }
                _ => return,
            },
        }
        self.area.redraw(cx);
    }
}

fn rect(x: f64, y: f64, width: f64, height: f64) -> Rect {
    Rect {
        pos: dvec2(x, y),
        size: dvec2(width.max(0.), height.max(0.)),
    }
}

impl Gallery {
    pub(in crate::app) fn draw_settings_matching(&mut self, cx: &mut Cx2d, frame: Rect) {
        let colors = self.palette();
        let mut panel = std::mem::take(&mut self.settings.matching);
        panel.actions.clear();
        let body = content(frame);
        let x = body.pos.x;
        let width = body.size.x;
        let start = body.pos.y - panel.scroll;
        let mut y = start;
        let edge = self.edge_frame(frame);
        let header = rect(x, edge.pos.y, width, edge.size.y);
        cx.begin_turtle(
            Walk {
                abs_pos: Some(header.pos),
                width: Size::Fixed(width),
                height: Size::Fixed(header.size.y),
                ..Default::default()
            },
            Layout::default(),
        );
        let offset = rect(
            frame.pos.x,
            frame.pos.y - panel.scroll,
            frame.size.x,
            frame.size.y,
        );
        let back = self.draw_accounts_header(cx, offset, "Matching images", "Back to Settings");
        panel.actions.push((back, Action::Back));
        self.empty_label.color = Vec4f::from_u32(colors.muted_foreground);
        if let Some(data) = &panel.data {
            self.empty_label.draw_abs(
                cx,
                dvec2(x, y),
                "When the same picture shows up more than once:",
            );
            y += 34.;
            let preferred = panel.choice() == MatchingChoice::PreferredOnly;
            let group_count = ChoiceRows::ITEMS.len() + usize::from(preferred);
            for (i, (choice, title, description)) in ChoiceRows::ITEMS.into_iter().enumerate() {
                let height = if description.is_empty() { 46. } else { 64. };
                let row = rect(x, y, width, height);
                let focused = panel.focus == Some(panel.actions.len());
                self.draw_segment_with_state(
                    cx,
                    row,
                    Face::stacked(i, group_count),
                    false,
                    focused,
                );
                let at = dvec2(x + 16., y + (height - 16.) / 2.);
                let selected = panel.choice() == choice;
                self.pill(
                    cx,
                    rect(at.x, at.y, 16., 16.),
                    if selected {
                        colors.primary
                    } else {
                        colors.input
                    },
                );
                self.pill(cx, rect(at.x + 1., at.y + 1., 14., 14.), colors.section);
                if selected {
                    self.pill(cx, rect(at.x + 4., at.y + 4., 8., 8.), colors.primary);
                }
                self.bar_text.color = Vec4f::from_u32(if panel.busy() {
                    colors.muted_foreground
                } else {
                    colors.foreground
                });
                let text_y = y + if description.is_empty() { 13. } else { 12. };
                self.bar_text.draw_abs(cx, dvec2(x + 44., text_y), title);
                if !description.is_empty() {
                    self.empty_label
                        .draw_abs(cx, dvec2(x + 44., text_y + 22.), description);
                }
                if !panel.busy() {
                    panel.actions.push((row, Action::Choose(choice)));
                }
                y += height + 2.;
            }
            if preferred {
                let inner = x + 16.;
                let inner_width = (width - 32.).max(1.);
                let cols = 3;
                let rows = data.providers.len().div_ceil(cols);
                let cards_height = rows as f64 * (CARD_HEIGHT + WIDTH_GAP) - WIDTH_GAP;
                let choice_hint = panel.sites().is_empty();
                let dirty = panel.sites_unsaved();
                let tail = if data.providers.is_empty() {
                    62.
                } else if choice_hint || dirty {
                    48.
                } else {
                    24.
                };
                let height = cards_height.max(0.) + tail;
                self.draw_account_segment(
                    cx,
                    rect(x, y, width, height),
                    Face::stacked(3, group_count),
                );
                if data.providers.is_empty() {
                    self.settings_paragraph(
                        cx,
                        inner,
                        y + 10.,
                        inner_width,
                        "No booru sites yet, so there is nothing to choose.",
                        colors.muted_foreground,
                    );
                    let link = rect(inner, y + 35., 79., 22.);
                    self.empty_label.color = Vec4f::from_u32(colors.primary);
                    self.empty_label.draw_abs(cx, link.pos, "Add a site ›");
                    panel.actions.push((link, Action::Accounts));
                } else {
                    let card_width = (inner_width - 2. * WIDTH_GAP) / 3.;
                    for (i, provider) in data.providers.iter().enumerate() {
                        let row = i / cols;
                        let col = i % cols;
                        let card = rect(
                            inner + col as f64 * (card_width + WIDTH_GAP),
                            y + 12. + row as f64 * (CARD_HEIGHT + WIDTH_GAP),
                            card_width,
                            CARD_HEIGHT,
                        );
                        let chosen = panel.sites().contains(&provider.key);
                        self.draw_segment_with_state(
                            cx,
                            card,
                            Face::Grid,
                            chosen,
                            panel.focus == Some(panel.actions.len()),
                        );
                        if chosen {
                            self.pill(
                                cx,
                                rect(
                                    card.pos.x + (card.size.x - 18.) / 2.,
                                    card.pos.y + 7.,
                                    18.,
                                    3.,
                                ),
                                colors.primary,
                            );
                        }
                        self.draw_account_logo(
                            cx,
                            &provider.url,
                            rect(
                                card.pos.x + (card.size.x - 22.) / 2.,
                                card.pos.y + 18.,
                                22.,
                                22.,
                            ),
                        );
                        let (title, _) =
                            chrome::fit_label(&provider.name, card.size.x - 10., |text| {
                                tags::measure(cx, &mut self.empty_label, text)
                            });
                        self.settings_button_label(
                            cx,
                            rect(card.pos.x, card.pos.y + 46., card.size.x, 22.),
                            &title,
                            if chosen {
                                colors.primary
                            } else {
                                colors.foreground
                            },
                        );
                        if !panel.busy() {
                            panel.actions.push((card, Action::Provider(i)));
                        }
                    }
                    let foot = y + cards_height + 22.;
                    if choice_hint {
                        self.empty_label.color = Vec4f::from_u32(colors.muted_foreground);
                        self.empty_label.draw_abs(
                            cx,
                            dvec2(inner, foot),
                            "Choose at least one site.",
                        );
                    } else if dirty {
                        let saving = panel.busy();
                        let label = if saving {
                            "Keeping these sites…"
                        } else {
                            "Keep these sites"
                        };
                        let bounds = rect(
                            inner,
                            foot - 6.,
                            tags::measure(cx, &mut self.empty_label, label) + 22.,
                            30.,
                        );
                        self.pill(
                            cx,
                            bounds,
                            if saving {
                                colors.muted_foreground
                            } else {
                                colors.primary
                            },
                        );
                        self.settings_button_label(cx, bounds, label, colors.primary_foreground);
                        if !saving {
                            panel.actions.push((bounds, Action::SaveSites));
                        }
                    }
                }
                y += height;
            }
            if data.choice != MatchingChoice::Off && data.status.running {
                y += 12.;
                self.draw_wave(cx, x + 12., y + 8., 22.);
                self.empty_label.color = Vec4f::from_u32(colors.muted_foreground);
                self.empty_label
                    .draw_abs(cx, dvec2(x + 32., y), "Looking for copies…");
                y += 24.;
            }
            if data.choice != MatchingChoice::Off {
                if let Some(error) = &data.status.error {
                    y += 10.;
                    y += self.settings_paragraph(
                        cx,
                        x,
                        y,
                        width,
                        &format!("Some copies were not handled: {error}"),
                        colors.destructive,
                    );
                    let trying = panel.pending == Some(Pending::Retry);
                    let label = if trying {
                        "Trying again…"
                    } else {
                        "Try again"
                    };
                    let button = rect(
                        x,
                        y + 3.,
                        tags::measure(cx, &mut self.empty_label, label) + 22.,
                        30.,
                    );
                    self.pill(cx, button, colors.button);
                    self.settings_button_label(cx, button, label, colors.foreground);
                    if !panel.busy() {
                        panel.actions.push((button, Action::Retry));
                    }
                    y += 35.;
                }
            }
            if let Some(error) = &panel.error {
                y += 10.;
                y += self.settings_paragraph(cx, x, y, width, error, colors.destructive);
            }
            y += 24.;
            let row = rect(x, y, width, 48.);
            self.draw_segment_with_state(
                cx,
                row,
                Face::Single,
                false,
                panel.focus == Some(panel.actions.len()),
            );
            self.bar_text.color = Vec4f::from_u32(if data.keep_all {
                colors.muted_foreground
            } else {
                colors.foreground
            });
            self.bar_text
                .draw_abs(cx, dvec2(x + 16., y + 14.), "Match by thumbnail");
            let switch = rect(x + width - 49., y + 14., 32., 20.);
            self.pill(
                cx,
                switch,
                if data.thumbnails && !data.keep_all {
                    colors.primary
                } else {
                    colors.input
                },
            );
            let knob = switch.pos.x + if data.thumbnails { 14. } else { 2. };
            self.pill(
                cx,
                rect(knob, switch.pos.y + 2., 16., 16.),
                colors.primary_foreground,
            );
            if !data.keep_all && !panel.busy() {
                panel.actions.push((row, Action::Thumbnails));
            }
            y += 56.;
            let message = if data.keep_all { KEEP_ALL } else { NOTE };
            y += self.settings_paragraph(
                cx,
                x + 4.,
                y,
                width - 8.,
                message,
                colors.muted_foreground,
            );
            let link = if data.keep_all {
                "Change in Backup & sync ›"
            } else {
                "Keep every file ›"
            };
            let bounds = rect(
                x + 4.,
                y,
                tags::measure(cx, &mut self.empty_label, link) + 2.,
                20.,
            );
            self.empty_label.color = Vec4f::from_u32(colors.primary);
            self.empty_label.draw_abs(cx, bounds.pos, link);
            panel.actions.push((bounds, Action::Sync));
            y += 24.;
        } else if let Some(error) = &panel.error {
            y += self.settings_paragraph(cx, x, y, width, error, colors.destructive);
            let retry = rect(x, y + 6., 92., 32.);
            self.pill(cx, retry, colors.button);
            self.settings_button_label(cx, retry, "Load it again", colors.foreground);
            panel.actions.push((retry, Action::Reload));
            y += 44.;
        } else {
            self.empty_label
                .draw_abs(cx, dvec2(x, y), "Loading duplicate settings…");
            y += 24.;
        }
        cx.end_turtle();
        panel.overflow = (y - start + 24. - body.size.y).max(0.);
        panel.scroll_by(0.);
        panel.actions.retain(|(rect, _)| {
            rect.pos.y >= frame.pos.y && rect.pos.y + rect.size.y <= frame.pos.y + frame.size.y
        });
        self.draw_navigation(cx, frame, Some(4));
        if frame.size.x >= chrome::WIDE {
            panel
                .actions
                .extend((0..4).map(|i| (chrome::menu_row(frame, i), Action::Navigate(i))));
        }
        self.draw_notice(cx, frame);
        if let Some(confirm) = &panel.confirm {
            match confirm {
                Confirm::Policy(preview) => {
                    if let Some(message) = loss_message(&preview.counts) {
                        self.draw_confirm_message(
                            cx,
                            frame,
                            "Apply this choice?",
                            &message,
                            crate::app::chrome::prompt::ConfirmButton::Primary("Apply"),
                            None,
                        );
                    }
                }
                Confirm::Thumbnails => self.draw_confirm_message(
                    cx,
                    frame,
                    "Match pictures by their thumbnails?",
                    THUMBNAIL_WARNING,
                    crate::app::chrome::prompt::ConfirmButton::Primary("Use thumbnails"),
                    None,
                ),
            }
        }
        self.settings.matching = panel;
    }

    pub(super) fn settings_paragraph(
        &mut self,
        cx: &mut Cx2d,
        x: f64,
        y: f64,
        width: f64,
        text: &str,
        color: u32,
    ) -> f64 {
        let old = self.empty_label.color;
        self.empty_label.color = Vec4f::from_u32(color);
        let bounds = self.empty_label.draw_walk_with_wrap(
            cx,
            Walk {
                abs_pos: Some(dvec2(x, y)),
                width: Size::Fixed(width.max(1.)),
                height: Size::fit(),
                ..Default::default()
            },
            Align::default(),
            true,
            text,
        );
        self.empty_label.color = old;
        bounds.size.y.max(18.)
    }

    pub(super) fn settings_button_label(
        &mut self,
        cx: &mut Cx2d,
        bounds: Rect,
        text: &str,
        color: u32,
    ) {
        let old = self.empty_label.color;
        self.empty_label.color = Vec4f::from_u32(color);
        let width = tags::measure(cx, &mut self.empty_label, text);
        self.empty_label.draw_abs(
            cx,
            bounds.pos + dvec2((bounds.size.x - width) / 2., (bounds.size.y - 16.) / 2.),
            text,
        );
        self.empty_label.color = old;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_plan_with_losses_has_a_confirmation_and_it_lists_both_counts() {
        assert_eq!(
            loss_message(&MatchingCounts {
                removed: 0,
                deleted: 0
            }),
            None
        );
        assert_eq!(
            loss_message(&MatchingCounts { removed: 1, deleted: 2 }).as_deref(),
            Some("GoonCave removes 1 favorite on the sites you did not choose and deletes 2 extra files, keeping one file for each picture."),
        );
    }

    #[test]
    fn preferred_provider_draft_only_saves_when_its_set_differs() {
        let mut panel = Matching {
            data: Some(Box::new(MatchingImages {
                choice: MatchingChoice::PreferredOnly,
                preferred: vec!["a".into(), "b".into()],
                providers: Vec::new(),
                thumbnails: false,
                keep_all: true,
                status: gooncave_core::MatchingStatus {
                    running: false,
                    error: None,
                },
            })),
            chosen: Some(vec!["b".into(), "a".into()]),
            ..Default::default()
        };
        assert!(!panel.sites_unsaved());
        panel.chosen = Some(vec!["b".into()]);
        assert!(panel.sites_unsaved());
        panel.dismiss_draft();
        assert_eq!(panel.sites(), ["a", "b"]);
    }
}
