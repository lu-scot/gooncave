pub(super) mod quality;
pub(in crate::app) mod tagging;
use super::*;
use crate::app::accounts::list::{content, Face};
use crate::app::chrome;
use crate::viewer::AXIS_THRESHOLD;
use gooncave_core::CACHE_LIMITS_GB as LIMITS;

const ROW_PAD: f64 = 14.;
const LABEL_HEIGHT: f64 = 20.;
const DESCRIPTION_HEIGHT: f64 = 16.;
const GROUP_HEADING: f64 = 28.;
const BETWEEN_GROUPS: f64 = 24.;
const CACHE_DESCRIPTION: &str = "Keeps what you opened, so it loads faster and offline.";
const OPTION_HEIGHT: f64 = 30.;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Select {
    Columns,
    DoubleTap,
    VideoSkip,
}

impl Select {
    fn options(self) -> &'static [u32] {
        match self {
            Self::Columns => &[0, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12],
            Self::DoubleTap => &[0, 1],
            Self::VideoSkip => &[5, 10, 15, 30],
        }
    }

    fn width(self) -> f64 {
        match self {
            Self::Columns => 116.,
            Self::DoubleTap => 154.,
            Self::VideoSkip => 121.,
        }
    }

    fn label(self, value: u32) -> String {
        match self {
            Self::Columns if value == 0 => "Automatic".into(),
            Self::Columns => value.to_string(),
            Self::DoubleTap => {
                if value == 0 {
                    "Zoom in".into()
                } else {
                    "Leave fullscreen".into()
                }
            }
            Self::VideoSkip => format!("{value} seconds"),
        }
    }

    fn current(self, gallery: &Gallery) -> u32 {
        match self {
            Self::Columns => gallery.max_columns as u32,
            Self::DoubleTap => u32::from(gallery.settings.double_tap == DoubleTap::Exit),
            Self::VideoSkip => gallery.settings.video_skip,
        }
    }

    fn change(self, value: u32) -> Change {
        match self {
            Self::Columns => Change::Columns(value as usize),
            Self::DoubleTap => Change::DoubleTap(if value == 0 {
                DoubleTap::Zoom
            } else {
                DoubleTap::Exit
            }),
            Self::VideoSkip => Change::VideoSkip(value),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Action {
    Cache,
    Tagging(bool),
    TaggingRetry,
    Back,
    Navigate(usize),
    OpenReplacement(usize),
    Change(Change),
    Unavailable(&'static str),
    Select(Select),
    #[cfg(target_os = "android")]
    Lock(crate::app::app_lock::Setting),
}

#[derive(Clone, Copy)]
enum Control {
    Switch,
    LiveSelect(Select),
    Cache,
    Tagging,
}

#[derive(Clone, Copy)]
struct Row {
    label: &'static str,
    description: &'static str,
    control: Control,
    action: Action,
}

impl Row {
    const fn live(label: &'static str, description: &'static str, change: Change) -> Self {
        Self {
            label,
            description,
            control: Control::Switch,
            action: Action::Change(change),
        }
    }

    const fn select(label: &'static str, description: &'static str, select: Select) -> Self {
        Self {
            label,
            description,
            control: Control::LiveSelect(select),
            action: Action::Select(select),
        }
    }

    fn checked(self, gallery: &Gallery) -> Option<(bool, Action)> {
        #[cfg(target_os = "android")]
        if let Action::Lock(setting) = self.action {
            let options = gallery.android_lock_options?;
            return Some((
                match setting {
                    crate::app::app_lock::Setting::Code => options.code,
                    crate::app::app_lock::Setting::Biometric => options.face,
                },
                self.action,
            ));
        }
        let action = match self.action {
            Action::Change(Change::PullFullscreen(_)) => {
                Change::PullFullscreen(!gallery.settings.pull_fullscreen)
            }
            Action::Change(Change::FullscreenActions(_)) => {
                Change::FullscreenActions(!gallery.settings.fullscreen_actions)
            }
            Action::Change(Change::KeepBestQuality(_)) => {
                Change::KeepBestQuality(!gallery.settings.keep_best_quality)
            }
            Action::Change(Change::DeleteAddedPhotos(_)) => {
                Change::DeleteAddedPhotos(!gallery.settings.delete_added_photos)
            }
            Action::Change(Change::DebugInfo(_)) => Change::DebugInfo(!gallery.settings.debug_info),
            Action::Change(Change::StackDuplicates(_)) => {
                Change::StackDuplicates(!gallery.explore_stack_duplicates)
            }
            Action::Change(Change::Statistics(_)) => {
                Change::Statistics(!gallery.settings.statistics?)
            }
            Action::Change(Change::Stars(_)) => Change::Stars(!gallery.stars_enabled),
            Action::Change(Change::AutoVote(_)) => {
                Change::AutoVote(!gallery.post_favorites.auto_vote)
            }
            Action::Change(Change::History(_)) => Change::History(!gallery.settings.tracking),
            Action::Change(Change::Trash(_)) => Change::Trash(!gallery.trash.enabled?),
            _ => return None,
        };
        let on = matches!(
            action,
            Change::Stars(false)
                | Change::PullFullscreen(false)
                | Change::FullscreenActions(false)
                | Change::StackDuplicates(false)
                | Change::KeepBestQuality(false)
                | Change::DeleteAddedPhotos(false)
                | Change::DebugInfo(false)
                | Change::AutoVote(false)
                | Change::Statistics(false)
                | Change::History(false)
                | Change::Trash(false)
        );
        Some((on, Action::Change(action)))
    }

    fn trailing_width(self) -> f64 {
        match self.control {
            Control::Switch => 52.,
            Control::LiveSelect(kind) => kind.width(),
            Control::Tagging => 112.,
            Control::Cache => 0.,
        }
    }
}

const GROUPS: &[(&str, &[Row])] = &[
    (
        "GESTURES",
        &[
            Row::live(
                "Drag for fullscreen",
                "Drag a picture down for fullscreen, and again to leave.",
                Change::PullFullscreen(false),
            ),
            Row::live(
                "Actions in fullscreen",
                "Show More actions in fullscreen too.",
                Change::FullscreenActions(false),
            ),
            Row::select(
                "Double tap in fullscreen",
                "What a double tap does in fullscreen.",
                Select::DoubleTap,
            ),
            Row::select(
                "Video skip",
                "How far a double tap on a video skips.",
                Select::VideoSkip,
            ),
        ],
    ),
    (
        "BROWSING",
        &[
            Row::live(
                "Library stars",
                "Star a file once a day, and sort the Library by stars.",
                Change::Stars(false),
            ),
            Row::live(
                "Upvote on favorite in explore",
                "Also upvote what you favorite in Explore.",
                Change::AutoVote(false),
            ),
            Row::live(
                "Stack duplicate posts in Explore",
                "Group copies of the same image from different providers.",
                Change::StackDuplicates(false),
            ),
            Row::live(
                "History",
                "Remembers what you saw. Turning it off deletes it.",
                Change::History(false),
            ),
            Row::select(
                "Maximum grid columns",
                "Columns in Explore and Gallery on wide screens.",
                Select::Columns,
            ),
        ],
    ),
    (
        "PRIVACY",
        &[
            Row::live(
                "Usage statistics",
                "Share daily usage statistics from this device.",
                Change::Statistics(false),
            ),
            #[cfg(target_os = "android")]
            Row {
                label: "Biometrics",
                description: "Asks for Biometrics when GoonCave opens, or after 5 minutes away.",
                control: Control::Switch,
                action: Action::Lock(crate::app::app_lock::Setting::Biometric),
            },
            #[cfg(target_os = "android")]
            Row {
                label: "Code",
                description: "Asks for your code when GoonCave opens, or after 5 minutes away.",
                control: Control::Switch,
                action: Action::Lock(crate::app::app_lock::Setting::Code),
            },
        ],
    ),
    (
        "DATA",
        &[
            Row {
                label: "Automatic tagging (WD14)",
                description: "Tags pictures on this device.",
                control: Control::Tagging,
                action: Action::TaggingRetry,
            },
            Row::live("Trash", "", Change::Trash(false)),
            Row {
                label: "Cache size",
                description: CACHE_DESCRIPTION,
                control: Control::Cache,
                action: Action::Cache,
            },
            Row::live(
                "Delete from iPhone after adding",
                "Removes pictures from iPhone once added.",
                Change::DeleteAddedPhotos(false),
            ),
            Row::live(
                "Keep the best quality",
                "Replaces files in library with a better quality version, if found on a site.",
                Change::KeepBestQuality(false),
            ),
            Row::live(
                "Debug info",
                "Show debug info on several options, like background usage, errors, etc.",
                Change::DebugInfo(false),
            ),
        ],
    ),
];

struct Picker {
    kind: Select,
    highlighted: usize,
    drag: Option<(f64, usize)>,
    first: usize,
    bounds: Rect,
    options: Vec<(Rect, usize)>,
}

impl Picker {
    fn new(kind: Select, value: u32) -> Self {
        let highlighted = kind.options().iter().position(|&n| n == value).unwrap_or(0);
        Self {
            kind,
            highlighted,
            drag: None,
            first: 0,
            bounds: Rect::default(),
            options: Vec::new(),
        }
    }

    fn drag_to(&mut self, y: f64) {
        let Some((origin, first)) = self.drag else {
            return;
        };
        let visible = self.options.len();
        if visible == 0 {
            return;
        }
        let rows = ((origin - y) / OPTION_HEIGHT).round() as isize;
        self.first = first
            .saturating_add_signed(rows)
            .min(self.kind.options().len() - visible);
        self.highlighted = self.highlighted.clamp(self.first, self.first + visible - 1);
    }

    fn move_focus(&mut self, step: i32) {
        self.highlighted = (self.highlighted as i32 + step)
            .clamp(0, self.kind.options().len() as i32 - 1) as usize;
    }
}

#[derive(Default)]
pub(super) struct Extra {
    scroll: f64,
    overflow: f64,
    actions: Vec<(Rect, Action)>,
    focus: Option<usize>,
    last_y: Option<f64>,
    picker: Option<Picker>,
    cache_drag: Option<Rect>,
    cache_draft: Option<usize>,
    tagging: tagging::State,
}

fn usage_label(bytes: u64) -> String {
    format!("{} used.", format_bytes(bytes))
}

pub(super) fn format_bytes(bytes: u64) -> String {
    let mut unit = "B";
    let mut divisor = 1u64;
    for next in ["kB", "MB", "GB", "TB"] {
        if bytes < divisor * 1000 {
            break;
        }
        divisor *= 1000;
        unit = next;
    }
    let factor = if divisor >= 1_000_000 { 10 } else { 1 };
    let rounded = (u128::from(bytes) * factor + u128::from(divisor / 2)) / u128::from(divisor);
    let value = rounded as f64 / factor as f64;
    format!("{value} {unit}")
}

fn cache_track(bounds: Rect) -> Rect {
    rect(
        bounds.pos + dvec2(20., bounds.size.y - 43.),
        (bounds.size.x - 40.).max(1.),
        32.,
    )
}

fn cache_position(track: Rect, x: f64) -> usize {
    (((x - track.pos.x) / track.size.x).clamp(0., 1.) * (LIMITS.len() - 1) as f64).round() as usize
}

fn cache_index(gb: u64) -> usize {
    LIMITS.iter().position(|&n| n == gb).unwrap_or_default()
}

impl Extra {
    fn commit_cache(&mut self, saved: u64) -> Option<Action> {
        self.cache_drag = None;
        let gb = LIMITS[self.cache_draft.take()?];
        (gb != saved).then_some(Action::Change(Change::CacheLimit(gb)))
    }

    pub(super) fn dismiss_picker(&mut self) -> bool {
        self.picker.take().is_some()
    }

    fn scroll_by(&mut self, delta: f64) {
        self.scroll = (self.scroll + delta).clamp(0., self.overflow);
    }

    fn keyboard_focus(&mut self, backwards: bool, frame: Rect) {
        let len = self.actions.len();
        if len == 0 {
            return;
        }
        let index = match self.focus {
            Some(i) if backwards => (i + len - 1) % len,
            Some(i) => (i + 1) % len,
            None if backwards => len - 1,
            None => 0,
        };
        let row = self.actions[index].0;
        if row.pos.y < frame.pos.y {
            self.scroll_by(row.pos.y - frame.pos.y);
        } else {
            self.scroll_by((row.pos.y + row.size.y - frame.pos.y - frame.size.y).max(0.));
        }
        self.focus = Some(index);
    }
}

fn rect(pos: Vec2d, width: f64, height: f64) -> Rect {
    Rect {
        pos,
        size: dvec2(width, height),
    }
}

fn measure(cx: &mut Cx2d, font: &mut DrawText, text: &str) -> f64 {
    font.layout(cx, 0., 0., None, false, Align::default(), text)
        .size_in_lpxs
        .width as f64
}

fn wrap<'a>(cx: &mut Cx2d, font: &mut DrawText, text: &'a str, width: f64) -> Vec<&'a str> {
    chrome::notice_lines(text, width.max(1.), |line| measure(cx, font, line))
}

impl Gallery {
    pub(in crate::app) fn settings_extra_input(&mut self, cx: &mut Cx, event: &Event) {
        if self.settings.confirming {
            self.confirm_input(cx, event);
            return;
        }
        let frame = self.area.rect(cx);
        let s = &mut self.settings.extra_ui;
        if let Some(picker) = &mut s.picker {
            match event {
                Event::KeyDown(e) => match e.key_code {
                    KeyCode::ArrowDown => picker.move_focus(1),
                    KeyCode::ArrowUp => picker.move_focus(-1),
                    KeyCode::Home => picker.highlighted = 0,
                    KeyCode::End => picker.highlighted = picker.kind.options().len() - 1,
                    KeyCode::ReturnKey | KeyCode::NumpadEnter | KeyCode::Space if !e.is_repeat => {
                        cx.action(Action::Change(
                            picker
                                .kind
                                .change(picker.kind.options()[picker.highlighted]),
                        ));
                        s.picker = None;
                    }
                    _ => return,
                },
                Event::Scroll(e) if picker.bounds.contains(e.abs) => {
                    picker.move_focus(e.scroll.y.signum() as i32);
                    e.handled_y.set(true);
                }
                Event::Pause | Event::FingerCancel(_) => picker.drag = None,
                _ => match event.hits(cx, self.area) {
                    Hit::FingerDown(e)
                        if e.device.is_primary_hit() && picker.bounds.contains(e.abs) =>
                    {
                        picker.drag = Some((e.abs.y, picker.first));
                    }
                    Hit::FingerMove(e) if picker.drag.is_some() => picker.drag_to(e.abs.y),
                    Hit::FingerUp(e)
                        if e.cancelled || (e.abs - e.abs_start).length() >= AXIS_THRESHOLD =>
                    {
                        picker.drag = None;
                    }
                    Hit::FingerUp(e)
                        if e.device.is_primary_hit()
                            && e.is_over
                            && (e.abs - e.abs_start).length() < AXIS_THRESHOLD =>
                    {
                        if let Some((_, index)) = picker.options.iter().find(|(bounds, _)| {
                            bounds.contains(e.abs) && bounds.contains(e.abs_start)
                        }) {
                            cx.action(Action::Change(
                                picker.kind.change(picker.kind.options()[*index]),
                            ));
                        }
                        s.picker = None;
                    }
                    _ => return,
                },
            }
            self.area.redraw(cx);
            return;
        }
        match event {
            Event::Scroll(e) => {
                s.scroll_by(e.scroll.y);
                e.handled_y.set(true);
            }
            Event::Pause | Event::FingerCancel(_) => {
                s.last_y = None;
                s.cache_drag = None;
                s.cache_draft = None;
            }
            Event::KeyUp(_) if s.cache_drag.is_none() && s.cache_draft.is_some() => {
                if let Some(action) = s.commit_cache(self.settings.cache_limit) {
                    cx.action(action);
                }
            }
            Event::KeyDown(e)
                if self.settings.pending == 0
                    && s.focus
                        .and_then(|i| s.actions.get(i))
                        .is_some_and(|(_, a)| *a == Action::Cache)
                    && matches!(
                        e.key_code,
                        KeyCode::ArrowLeft
                            | KeyCode::ArrowRight
                            | KeyCode::ArrowUp
                            | KeyCode::ArrowDown
                            | KeyCode::Home
                            | KeyCode::End
                    ) =>
            {
                let current = s
                    .cache_draft
                    .unwrap_or_else(|| cache_index(self.settings.cache_limit));
                let last = LIMITS.len() - 1;
                s.cache_draft = Some(match e.key_code {
                    KeyCode::Home => 0,
                    KeyCode::End => last,
                    KeyCode::ArrowLeft | KeyCode::ArrowDown => current.saturating_sub(1),
                    _ => (current + 1).min(last),
                });
            }
            Event::KeyDown(e) => match e.key_code {
                KeyCode::Tab | KeyCode::ArrowDown | KeyCode::ArrowUp => {
                    s.keyboard_focus(e.modifiers.shift || e.key_code == KeyCode::ArrowUp, frame);
                }
                KeyCode::ReturnKey | KeyCode::NumpadEnter | KeyCode::Space if !e.is_repeat => {
                    if let Some((_, action)) = s.focus.and_then(|i| s.actions.get(i)) {
                        cx.action(*action);
                    }
                }
                _ => return,
            },
            _ => match event.hits(cx, self.area) {
                Hit::FingerDown(e) if e.device.is_primary_hit() => {
                    s.last_y = Some(e.abs.y);
                    s.focus = None;
                    if self.settings.pending == 0 {
                        if let Some((i, track)) =
                            s.actions.iter().enumerate().find_map(|(i, (r, a))| {
                                let track = cache_track(*r);
                                (*a == Action::Cache && track.contains(e.abs)).then_some((i, track))
                            })
                        {
                            s.last_y = None;
                            s.focus = Some(i);
                            s.cache_drag = Some(track);
                            s.cache_draft = Some(cache_position(track, e.abs.x));
                        }
                    }
                }
                Hit::FingerMove(e) => {
                    if let Some(track) = s.cache_drag {
                        s.cache_draft = Some(cache_position(track, e.abs.x));
                    } else if let Some(last) = s.last_y.replace(e.abs.y) {
                        s.scroll_by(last - e.abs.y);
                    }
                }
                Hit::FingerUp(e) => {
                    s.last_y = None;
                    if e.cancelled {
                        s.cache_drag = None;
                        s.cache_draft = None;
                        self.area.redraw(cx);
                        return;
                    }
                    if let Some(track) = s.cache_drag {
                        s.cache_draft = Some(cache_position(track, e.abs.x));
                        if let Some(action) = s.commit_cache(self.settings.cache_limit) {
                            cx.action(action);
                        }
                    } else if e.device.is_primary_hit()
                        && e.is_over
                        && (e.abs - e.abs_start).length() < AXIS_THRESHOLD
                    {
                        if let Some((_, action)) = s.actions.iter().find(|(bounds, _)| {
                            bounds.contains(e.abs) && bounds.contains(e.abs_start)
                        }) {
                            cx.action(*action);
                        }
                    }
                }
                _ => return,
            },
        }
        self.area.redraw(cx);
    }

    pub(in crate::app) fn draw_settings_extra(&mut self, cx: &mut Cx2d, frame: Rect) {
        let colors = self.palette();
        let mut state = std::mem::take(&mut self.settings.extra_ui);
        state.actions.clear();
        let wide = frame.size.x >= chrome::WIDE;
        let mut body = content(frame);
        let gutter = if wide && !cfg!(any(target_os = "android", target_os = "ios")) {
            15.
        } else {
            0.
        };
        body.size.x = (body.size.x - gutter).max(0.);
        let at = frame.pos.y - state.scroll;
        let original_font_size = self.empty_label.text_style.font_size;
        self.empty_label.text_style.font_size *= 0.98;
        let mut y = body.pos.y - state.scroll;
        let edge = self.edge_frame(frame);
        let header = rect(dvec2(body.pos.x, edge.pos.y), body.size.x, edge.size.y);
        cx.begin_turtle(
            Walk {
                abs_pos: Some(header.pos),
                width: Size::Fixed(header.size.x),
                height: Size::Fixed(header.size.y),
                ..Default::default()
            },
            Layout::default(),
        );
        let header_frame = rect(dvec2(frame.pos.x, at), frame.size.x, frame.size.y);
        let back = self.draw_accounts_header(cx, header_frame, "Extra", "Back to Settings");
        state.actions.push((back, Action::Back));
        let trash_text = format!("Keeps deleted files {TRASH_DAYS} days. Deleting also removes site favorites that sync deletions.");
        let mut icon = 0;
        let cache_description = match self.settings.cache_usage.as_ref() {
            Some(Ok(bytes)) => format!("{CACHE_DESCRIPTION} {}", usage_label(*bytes)),
            Some(Err(_)) => format!("{CACHE_DESCRIPTION} The space used could not be read."),
            None => CACHE_DESCRIPTION.to_owned(),
        };
        let progress = self.settings.quality.as_ref().map(|result| {
            quality::Layout::new(cx, &mut self.empty_label, body.size.x - 72., result, colors)
        });
        let tagging = tagging::Layout::new(
            cx,
            &mut self.empty_label,
            body.size.x - 72.,
            &state.tagging,
            self.settings.debug_info,
        );
        let mut anchor = None;
        for &(name, rows) in GROUPS {
            self.empty_label.color = Vec4f::from_u32(colors.muted_foreground);
            self.empty_label
                .draw_abs(cx, dvec2(body.pos.x + 16., y + 1.5), name);
            y += GROUP_HEADING;
            let group_y = y;
            let mut geometry = Vec::new();
            for &row in rows {
                #[cfg(target_os = "android")]
                if matches!(
                    row.action,
                    Action::Lock(crate::app::app_lock::Setting::Biometric)
                ) && !self
                    .android_lock_options
                    .is_some_and(|options| options.biometry || options.face)
                {
                    continue;
                }
                if !cfg!(target_os = "ios")
                    && matches!(row.action, Action::Change(Change::DeleteAddedPhotos(_)))
                {
                    continue;
                }
                let text_width = body.size.x - 84. - row.trailing_width();
                let labels = wrap(cx, &mut self.bar_text, row.label, text_width);
                let desc = if matches!(row.action, Action::Change(Change::Trash(_))) {
                    &trash_text
                } else {
                    row.description
                };
                let descriptions = wrap(cx, &mut self.empty_label, desc, text_width);
                let row_height = match row.control {
                    Control::Cache => {
                        let lines = wrap(
                            cx,
                            &mut self.empty_label,
                            &cache_description,
                            body.size.x - 40.,
                        );
                        88. + lines.len() as f64 * DESCRIPTION_HEIGHT
                    }
                    _ => {
                        ROW_PAD * 2.
                            + labels.len() as f64 * LABEL_HEIGHT
                            + descriptions.len() as f64 * DESCRIPTION_HEIGHT
                    }
                };
                let bounds = rect(dvec2(body.pos.x, y), body.size.x, row_height);
                let panel = progress
                    .as_ref()
                    .filter(|_| matches!(row.action, Action::Change(Change::KeepBestQuality(_))));
                geometry.push((row, bounds, icon, labels, descriptions, panel));
                #[cfg(target_os = "android")]
                let lock_row = matches!(row.action, Action::Lock(_));
                #[cfg(not(target_os = "android"))]
                let lock_row = false;
                if !lock_row && !matches!(row.action, Action::Change(Change::DeleteAddedPhotos(_)))
                {
                    icon += 1;
                }
                y += row_height
                    + panel.map_or(0., |p| p.height)
                    + if matches!(row.control, Control::Tagging) {
                        tagging.height
                    } else {
                        0.
                    }
                    + 2.;
            }
            self.draw_account_segment(
                cx,
                rect(dvec2(body.pos.x, group_y), body.size.x, y - group_y - 2.),
                Face::Single,
            );
            let len = geometry.len();
            for (index, (row, bounds, icon, labels, descriptions, panel)) in
                geometry.into_iter().enumerate()
            {
                let central_height = (labels.len() as f64 * LABEL_HEIGHT
                    + descriptions.len() as f64 * DESCRIPTION_HEIGHT)
                    .max(32.);
                let right = bounds.pos.x + bounds.size.x - 20.;
                let control = rect(
                    dvec2(
                        right - row.trailing_width(),
                        bounds.pos.y + ROW_PAD + (central_height - 32.) * 0.5,
                    ),
                    row.trailing_width(),
                    32.,
                );
                let (checked, action) = row.checked(self).unwrap_or((false, row.action));
                let action = if matches!(row.control, Control::Tagging) {
                    state.tagging.action().unwrap_or(Action::TaggingRetry)
                } else if self.trash.enabled.is_none()
                    && matches!(action, Action::Change(Change::Trash(_)))
                {
                    Action::Unavailable("Trash")
                } else {
                    action
                };
                let focus = state.focus == Some(state.actions.len());
                if !matches!(row.control, Control::Tagging) || state.tagging.action().is_some() {
                    state.actions.push((bounds, action));
                }
                if matches!(action, Action::Select(kind) if state.picker.as_ref().is_some_and(|p| p.kind == kind))
                {
                    anchor = Some(control);
                }
                if let Some(layout) = panel {
                    layout.draw(self, cx, bounds, &mut state.actions, state.focus);
                }
                let end = bounds.size.y
                    + panel.map_or(0., |p| p.height)
                    + if matches!(row.control, Control::Tagging) {
                        tagging.height
                    } else {
                        0.
                    };
                if bounds.pos.y + end < edge.pos.y || bounds.pos.y > edge.pos.y + edge.size.y {
                    continue;
                }
                self.draw_extra_row(
                    cx,
                    bounds,
                    control,
                    central_height,
                    row,
                    labels,
                    descriptions,
                    icon,
                    checked,
                    state.tagging.button(),
                );
                if matches!(row.control, Control::Tagging) {
                    tagging.draw(self, cx, bounds, &mut state.actions, state.focus);
                }
                if action == Action::Cache {
                    let position = state
                        .cache_draft
                        .unwrap_or_else(|| cache_index(self.settings.cache_limit));
                    self.draw_extra_cache(cx, bounds, &cache_description, position);
                    if focus {
                        self.focus_pill.draw_abs(cx, cache_track(bounds));
                    }
                }
                if focus && control.size.x > 0. {
                    self.focus_pill.draw_abs(cx, control);
                }
                if index + 1 < len {
                    self.surface.color = Vec4f::from_u32(colors.page);
                    self.surface
                        .draw_abs(cx, rect(bounds.pos + dvec2(0., end), bounds.size.x, 2.));
                }
            }
            y += BETWEEN_GROUPS - 2.;
        }
        self.empty_label.text_style.font_size = original_font_size;
        let status = if self.settings.pending > 0 {
            Some("Saving…")
        } else {
            self.settings.error.as_deref()
        };
        if let Some(status) = status {
            let color = if self.settings.pending > 0 {
                colors.muted_foreground
            } else {
                colors.destructive
            };
            self.bar_text.color = Vec4f::from_u32(color);
            for (line, text) in wrap(cx, &mut self.bar_text, status, body.size.x)
                .into_iter()
                .enumerate()
            {
                self.bar_text
                    .draw_abs(cx, dvec2(body.pos.x, y + line as f64 * LABEL_HEIGHT), text);
            }
            y += LABEL_HEIGHT;
        }
        cx.end_turtle();
        state.overflow = (y + state.scroll - 8. - frame.pos.y - frame.size.y).max(0.);
        if state.scroll > state.overflow {
            state.scroll = state.overflow;
            self.area.redraw(cx);
        }
        if gutter > 0. && state.overflow > 0. {
            let track = frame.size.y - 36.;
            let thumb = (track * frame.size.y / (frame.size.y + state.overflow)).max(20.);
            self.pill(
                cx,
                rect(
                    frame.pos
                        + dvec2(
                            frame.size.x - 12.,
                            18. + (track - thumb) * state.scroll / state.overflow,
                        ),
                    9.,
                    thumb,
                ),
                colors.button,
            );
        }
        self.draw_navigation(cx, frame, Some(4));
        if wide {
            state.actions.extend((0..5).map(|i| {
                (
                    chrome::menu_row(frame, i),
                    if i < 4 {
                        Action::Navigate(i)
                    } else {
                        Action::Back
                    },
                )
            }));
        }
        if let (Some(picker), Some(anchor)) = (&mut state.picker, anchor) {
            self.draw_extra_picker(cx, frame, picker, anchor);
        }
        self.draw_notice(cx, frame);
        if self.settings.confirming {
            self.draw_confirm_message(
                cx, frame, "Turn off History?",
                "Every post and opened file History saved is deleted, here and on the devices this one syncs with.",
                crate::app::chrome::prompt::ConfirmButton::Destructive("Turn off and delete"), None,
            );
        }
        self.settings.extra_ui = state;
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_extra_row(
        &mut self,
        cx: &mut Cx2d,
        bounds: Rect,
        control: Rect,
        central_height: f64,
        row: Row,
        labels: Vec<&str>,
        descriptions: Vec<&str>,
        icon: usize,
        checked: bool,
        tagging_label: &str,
    ) {
        let colors = self.palette();
        let glyph = match icon {
            #[cfg(target_os = "android")]
            _ if matches!(
                row.action,
                Action::Lock(crate::app::app_lock::Setting::Code)
            ) =>
            {
                &mut self.lock_key_icon
            }
            #[cfg(target_os = "android")]
            _ if matches!(
                row.action,
                Action::Lock(crate::app::app_lock::Setting::Biometric)
            ) =>
            {
                &mut self.lock_biometric_icon
            }
            _ if matches!(row.action, Action::Change(Change::DeleteAddedPhotos(_))) => {
                &mut self.extra_delete_photo_icon
            }
            0 => &mut self.extra_move_icon,
            1 => &mut self.more_icon,
            2 => &mut self.extra_pointer_icon,
            3 => &mut self.extra_fast_icon,
            4 => &mut self.star_icon,
            5 => &mut self.extra_vote_icon,
            6 => &mut self.extra_layers_icon,
            7 => &mut self.history_icon,
            8 => &mut self.extra_columns_icon,
            9 => &mut self.extra_stats_icon,
            10 => &mut self.tags_icon,
            11 => &mut self.delete_icon,
            12 => &mut self.extra_drive_icon,
            13 => &mut self.extra_upscale_icon,
            _ => &mut self.settings_report_icon,
        };
        let cache = matches!(row.control, Control::Cache);
        chrome::glyph(
            cx,
            glyph,
            bounds.pos
                + dvec2(
                    20.,
                    if cache {
                        14.
                    } else {
                        ROW_PAD + central_height * 0.5 - 10.
                    },
                ),
            20.,
            colors.muted_foreground,
        );
        self.bar_text.color = Vec4f::from_u32(colors.foreground);
        for (i, title) in labels.iter().enumerate() {
            self.bar_text.draw_abs(
                cx,
                bounds.pos + dvec2(52., ROW_PAD + i as f64 * LABEL_HEIGHT),
                title,
            );
        }
        if cache {
            return;
        }
        self.empty_label.color = Vec4f::from_u32(colors.muted_foreground);
        let desc_y = ROW_PAD + labels.len() as f64 * LABEL_HEIGHT;
        for (i, line) in descriptions.iter().enumerate() {
            self.empty_label.draw_abs(
                cx,
                bounds.pos + dvec2(52., desc_y + i as f64 * DESCRIPTION_HEIGHT - 1.),
                line,
            );
        }
        match row.control {
            Control::Switch => {
                let ready = self.settings.pending == 0;
                self.draw_extra_switch(
                    cx,
                    control,
                    checked,
                    !ready
                        || matches!(row.action, Action::Change(Change::Trash(_)))
                            && self.trash.enabled.is_none(),
                );
            }
            Control::LiveSelect(kind) => {
                self.draw_extra_select(cx, control, &kind.label(kind.current(self)), true)
            }
            Control::Tagging => {
                self.draw_extra_select(cx, control, tagging_label, false);
            }
            Control::Cache => {}
        }
    }

    fn draw_extra_switch(&mut self, cx: &mut Cx2d, bounds: Rect, on: bool, busy: bool) {
        let colors = self.palette();
        let alpha = if busy { 0x99 } else { 0xff };
        let color = |rgba| rgba & 0xffffff00 | alpha;
        self.pill(
            cx,
            bounds,
            color(if on { colors.primary } else { colors.input }),
        );
        if !on {
            self.pill(
                cx,
                rect(bounds.pos + dvec2(2., 2.), 48., 28.),
                color(colors.button),
            );
        }
        let size = if on { 24. } else { 16. };
        let pos = bounds.pos + if on { dvec2(24., 4.) } else { dvec2(8., 8.) };
        self.pill(
            cx,
            rect(pos, size, size),
            color(if on {
                colors.primary_foreground
            } else {
                colors.input
            }),
        );
    }

    fn draw_extra_select(&mut self, cx: &mut Cx2d, bounds: Rect, label: &str, arrow: bool) {
        let colors = self.palette();
        self.pill(cx, bounds, colors.button);
        let text_width = measure(cx, &mut self.empty_label, label);
        let width = text_width + if arrow { 20. } else { 0. };
        let x = bounds.pos.x + (bounds.size.x - width) * 0.5;
        self.empty_label.color = Vec4f::from_u32(colors.foreground);
        self.empty_label
            .draw_abs(cx, dvec2(x, bounds.pos.y + 8.), label);
        if arrow {
            chrome::glyph(
                cx,
                &mut self.explore_vote_down_icon,
                dvec2(x + text_width + 8., bounds.pos.y + 10.),
                12.,
                colors.foreground,
            );
        }
    }

    fn draw_extra_cache(
        &mut self,
        cx: &mut Cx2d,
        bounds: Rect,
        description: &str,
        position: usize,
    ) {
        let colors = self.palette();
        let label = match LIMITS[position] {
            0 => "Unlimited".to_string(),
            gb => format!("{gb} GB"),
        };
        let label_width = measure(cx, &mut self.bar_text, &label);
        self.bar_text.draw_abs(
            cx,
            bounds.pos + dvec2(bounds.size.x - label_width - 20., ROW_PAD),
            &label,
        );
        self.empty_label.color = Vec4f::from_u32(colors.muted_foreground);
        for (i, line) in wrap(cx, &mut self.empty_label, description, bounds.size.x - 40.)
            .iter()
            .enumerate()
        {
            self.empty_label.draw_abs(
                cx,
                bounds.pos + dvec2(20., 42. + i as f64 * DESCRIPTION_HEIGHT),
                line,
            );
        }
        let track = cache_track(bounds);
        let at = track.pos + dvec2(0., 12.);
        let width = track.size.x * position as f64 / (LIMITS.len() - 1) as f64;
        self.pill(cx, rect(at, track.size.x, 8.), colors.input);
        if width > 0. {
            self.pill(cx, rect(at, width, 8.), colors.primary);
        }
        self.pill(
            cx,
            rect(at + dvec2(width - 2., -6.), 4., 20.),
            colors.primary,
        );
    }

    fn draw_extra_picker(&mut self, cx: &mut Cx2d, frame: Rect, picker: &mut Picker, anchor: Rect) {
        let colors = self.palette();
        let options = picker.kind.options();
        let visible = ((frame.size.y - 32.) / OPTION_HEIGHT).floor().max(1.) as usize;
        let count = visible.min(options.len());
        picker.first = picker
            .first
            .min(picker.highlighted)
            .max((picker.highlighted + 1).saturating_sub(count))
            .min(options.len() - count);
        let height = count as f64 * OPTION_HEIGHT + 12.;
        let top = if anchor.pos.y + anchor.size.y + height + 12. <= frame.pos.y + frame.size.y {
            anchor.pos.y + anchor.size.y + 4.
        } else {
            anchor.pos.y - height - 4.
        };
        let y = top.clamp(
            frame.pos.y + 4.,
            (frame.pos.y + frame.size.y - height - 4.).max(frame.pos.y + 4.),
        );
        let bounds = rect(dvec2(anchor.pos.x, y), anchor.size.x, height);
        picker.bounds = bounds;
        picker.options.clear();
        self.suggestion_surface.color = Vec4f::from_u32(colors.popover);
        self.suggestion_surface.draw_abs(cx, bounds);
        for (i, value) in options
            .iter()
            .copied()
            .enumerate()
            .skip(picker.first)
            .take(count)
        {
            let item = rect(
                bounds.pos + dvec2(6., 6. + (i - picker.first) as f64 * OPTION_HEIGHT),
                bounds.size.x - 12.,
                OPTION_HEIGHT,
            );
            picker.options.push((item, i));
            self.pill(
                cx,
                item,
                if i == picker.highlighted {
                    colors.primary
                } else {
                    colors.button
                },
            );
            self.empty_label.color = Vec4f::from_u32(if i == picker.highlighted {
                colors.primary_foreground
            } else {
                colors.foreground
            });
            self.empty_label
                .draw_abs(cx, item.pos + dvec2(10., 7.), &picker.kind.label(value));
        }
    }

    pub(super) fn open_extra_picker(&mut self, select: Select) {
        self.settings.extra_ui.picker = Some(Picker::new(select, select.current(self)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cache_usage_uses_decimal_units_and_rounds_once() {
        assert_eq!(usage_label(0), "0 B used.");
        assert_eq!(usage_label(1500), "2 kB used.");
        assert_eq!(usage_label(1_250_000), "1.3 MB used.");
        assert_eq!(usage_label(2_000_000_000), "2 GB used.");
    }

    #[test]
    fn cache_drag_only_commits_the_final_stop_and_clamps_outside() {
        let track = cache_track(rect(dvec2(0., 0.), 440., 100.));
        let mut state = Extra::default();
        for (x, gb) in [(-40., 1), (120., 3), (220., 5), (320., 10), (500., 0)] {
            let at = cache_position(track, x);
            assert_eq!(LIMITS[at], gb);
            state.cache_draft = Some(at);
        }
        assert_eq!(
            state.commit_cache(3),
            Some(Action::Change(Change::CacheLimit(0)))
        );
        assert_eq!(state.commit_cache(3), None);
        state.cache_draft = Some(cache_index(3));
        assert_eq!(state.commit_cache(3), None);
    }

    #[test]
    fn landscape_drag_reaches_last_column_and_returns_to_automatic() {
        let mut picker = Picker::new(Select::Columns, 0);
        picker.options = (0..10).map(|i| (Rect::default(), i)).collect();
        picker.drag = Some((250., picker.first));
        picker.drag_to(100.);
        assert_eq!(picker.kind.options()[picker.first + 9], 12);
        assert!(picker.highlighted >= picker.first);
        picker.drag_to(250.);
        assert_eq!(picker.first, 0);
        picker.drag = None;
        picker.drag_to(100.);
        assert_eq!(picker.first, 0);
    }

    #[test]
    fn selectors_reopen_at_saved_value_and_map_visible_choices() {
        let mut picker = Picker::new(Select::VideoSkip, 15);
        assert_eq!(picker.highlighted, 2);
        picker.move_focus(5);
        assert_eq!(
            picker
                .kind
                .change(picker.kind.options()[picker.highlighted]),
            Change::VideoSkip(30)
        );
        let picker = Picker::new(Select::Columns, 0);
        assert_eq!(
            picker.kind.label(picker.kind.options()[picker.highlighted]),
            "Automatic"
        );
        assert_eq!(Select::Columns.options().last(), Some(&12));
        assert!(!Select::Columns.options().contains(&1));
    }
}
