use super::super::*;
use super::list::{account_engine_features, account_engine_label, Face};
use crate::accounts::{
    form::{DetectionState, Field, Form, Mode},
    Catalog, Engine, Preset, Site,
};

const REFRESH_HELP: &str = "Reads every post this site tagged again, one at a time, and keeps the better answer. Nothing is deleted.";
const FA_WARNING: &str = "Unofficial FurAffinity integration. GoonCave uses your session to read and update favorites. FurAffinity does not support this app and may block automated traffic. GoonCave limits requests to one per second and retries temporary failures. Use at your own risk and sign in again if the session expires.";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(in crate::app) enum Action {
    Preset(usize),
    Add,
    Save,
    Clear(Field),
    SignIn,
    Help(Field),
    Test,
    Remove,
    RefreshTags,
    StopRefresh,
    RefreshHelp,
    ToggleEnabled,
    ToggleAutomatic,
    ToggleReverse,
    OptionHelp(Setting),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(in crate::app) enum Setting {
    Automatic,
    Reverse,
}

impl Setting {
    fn help(self) -> &'static str {
        match self {
            Self::Automatic => "While GoonCave runs, new favorites on this site arrive within 15 minutes, with a full check when the app starts and once a day. No need to press Sync yourself.",
            Self::Reverse => "When you delete a file in the app, also remove it from your favorites on this site.",
        }
    }
}

#[derive(Default)]
pub(in crate::app) struct Editor {
    viewport: Rect,
    fields: Vec<(Field, Rect)>,
    engine: Option<Rect>,
    targets: Vec<(Rect, Action)>,
    pub(super) controls: Vec<(Rect, Action, String, Option<bool>)>,
    content_height: f64,
    help: Option<Action>,
    hover_help: Option<Action>,
    pub(super) help_targets: Vec<(Rect, Action, &'static str)>,
    help_panel: Option<Rect>,
}

impl Editor {
    pub(in crate::app) fn field(&self, field: Field) -> Option<Rect> {
        self.fields
            .iter()
            .find(|(key, _)| *key == field)
            .map(|(_, rect)| *rect)
    }

    pub(in crate::app) fn engine(&self) -> Option<Rect> {
        self.engine
    }

    pub(in crate::app) fn tap(&self, pos: Vec2d) -> Option<Action> {
        self.viewport.contains(pos).then_some(())?;
        self.targets
            .iter()
            .rev()
            .find_map(|(r, action)| r.contains(pos).then_some(*action))
    }

    pub(in crate::app) fn content_height(&self) -> f64 {
        self.content_height
    }

    pub(super) fn toggle_help(&mut self, action: Action) {
        self.help = (self.help != Some(action)).then_some(action);
    }

    pub(super) fn dismiss_help(&mut self) -> bool {
        let open = self.help.take().is_some() || self.hover_help.is_some();
        self.hover_help = None;
        self.help_panel = None;
        open
    }

    pub(super) fn hover_help(&mut self, pos: Option<Vec2d>) -> (bool, bool) {
        let hovered = pos.and_then(|pos| self.help_at(pos));
        let changed = std::mem::replace(&mut self.hover_help, hovered) != hovered;
        (hovered.is_some(), changed)
    }

    pub(super) fn help_at(&self, pos: Vec2d) -> Option<Action> {
        self.viewport.contains(pos).then_some(())?;
        self.help_targets
            .iter()
            .find_map(|(bounds, action, _)| bounds.contains(pos).then_some(*action))
    }

    pub(super) fn help_consumes_tap(&mut self, point: Vec2d, start: Vec2d) -> bool {
        if self.help.is_none() {
            return false;
        }
        if self
            .help_at(point)
            .is_some_and(|action| self.help_at(start) == Some(action))
        {
            return false;
        }
        if !self.help_panel.is_some_and(|panel| panel.contains(point)) {
            self.dismiss_help();
        }
        true
    }

    fn add_help(&mut self, bounds: Rect, action: Action, text: &'static str) {
        self.targets.push((bounds, action));
        self.help_targets.push((bounds, action, text));
    }

    fn add_control(&mut self, bounds: Rect, action: Action, label: &str, checked: Option<bool>) {
        self.targets.push((bounds, action));
        self.controls.push((bounds, action, label.into(), checked));
    }

    fn set_field(&mut self, field: Field, r: Rect) {
        if within(self.viewport, r) {
            self.fields.push((field, r));
        }
    }
}

fn within(outer: Rect, inner: Rect) -> bool {
    inner.pos.x >= outer.pos.x
        && inner.pos.y >= outer.pos.y
        && inner.pos.x + inner.size.x <= outer.pos.x + outer.size.x
        && inner.pos.y + inner.size.y <= outer.pos.y + outer.size.y
}

fn rect(x: f64, y: f64, w: f64, h: f64) -> Rect {
    Rect {
        pos: dvec2(x, y),
        size: dvec2(w.max(0.), h.max(0.)),
    }
}

fn host(address: &str) -> &str {
    address
        .split_once("://")
        .map_or(address, |(_, tail)| tail)
        .split(['/', '?', '#'])
        .next()
        .unwrap_or("")
        .rsplit('@')
        .next()
        .unwrap_or("")
}

fn measure(cx: &mut Cx2d, font: &mut DrawText, text: &str) -> f64 {
    font.layout(cx, 0., 0., None, false, Align::default(), text)
        .size_in_lpxs
        .width as f64
}

fn line(cx: &mut Cx2d, font: &mut DrawText, pos: Vec2d, color: u32, text: &str) {
    font.color = Vec4f::from_u32(color);
    font.draw_abs(cx, pos, text);
}

pub(super) fn wrapped(
    cx: &mut Cx2d,
    font: &mut DrawText,
    pos: Vec2d,
    width: f64,
    color: u32,
    text: &str,
) -> f64 {
    let lines = chrome::notice_lines(text, width, |s| measure(cx, font, s));
    for (i, label) in lines.iter().enumerate() {
        line(cx, font, pos + dvec2(0., i as f64 * 20.), color, label);
    }
    lines.len() as f64 * 20.
}

#[derive(Clone, Copy)]
enum OfferIcon {
    Browse,
    Key,
    SignIn,
}

#[derive(Default)]
struct OfferContext {
    features: Vec<&'static str>,
    favorites: bool,
    credentials: Vec<&'static str>,
    furaffinity: bool,
    gelbooru: bool,
}

impl OfferContext {
    fn new(engine: Option<&Engine>) -> Self {
        let Some(engine) = engine else {
            return Self::default();
        };
        let credentials = match engine.credential_schema.as_str() {
            "username+apikey" => vec!["Username", "API key"],
            "userid+apikey" => vec!["User ID", "API key"],
            "apikey-only" => vec!["API key"],
            "token" => vec!["Token"],
            _ => Vec::new(),
        };
        Self {
            features: account_engine_features(engine),
            favorites: engine.default_capabilities.favorites,
            credentials,
            furaffinity: engine.engine == "furaffinity",
            gelbooru: engine.engine == "gelbooru" && engine.supports_session_cookie,
        }
    }

    fn lines(&self, show_browse: bool) -> Vec<(OfferIcon, String)> {
        let mut lines = Vec::new();
        if show_browse {
            let text = if self.features.is_empty() {
                "Browse in Explore".into()
            } else {
                format!("Browse in Explore · {}", self.features.join(" · "))
            };
            lines.push((OfferIcon::Browse, text));
        }
        if self.favorites {
            if self.furaffinity {
                lines.push((
                    OfferIcon::Key,
                    "Favorites need cookies a and b from your browser".into(),
                ));
            } else if !self.credentials.is_empty() {
                lines.push((
                    OfferIcon::Key,
                    format!("Favorites need your {}", self.credentials.join(" and ")),
                ));
            }
            if self.gelbooru {
                lines.push((
                    OfferIcon::SignIn,
                    "Adding and removing favorites also needs a sign-in".into(),
                ));
            }
        }
        lines
    }
}

struct Credential {
    field: Field,
    label: &'static str,
    hint: &'static str,
    saved: bool,
    help: Option<&'static str>,
}

impl Credential {
    fn for_field(field: Field, form: &Form, site: &Site) -> Self {
        let hint = match field {
            Field::Username if site.engine == "gelbooru" => {
                "The number after user_id= on the account options page."
            }
            Field::Username => "Whose favorites GoonCave syncs.",
            Field::ApiKey if site.engine_credential_schema == "token" => {
                "Lets GoonCave search as you."
            }
            Field::ApiKey => "Lets GoonCave search and read your favorites.",
            Field::SessionCookie => "Lets GoonCave add and remove favorites.",
            _ => "",
        };
        let help = match field {
            Field::Username | Field::ApiKey if site.engine == "gelbooru" => Some("Find your API key and User ID under My Account → Options → API Access Credentials."),
            Field::SessionCookie => Some("Your browser's site session lets GoonCave add or remove favorites. Use Sign in if it is available for this account."),
            Field::CookieA => Some("Enter cookies a and b from the same signed-in FurAffinity session. Enter a new pair when the favorites stop syncing."),
            _ => None,
        };
        Self {
            field,
            label: form.label(field),
            hint,
            saved: form.saved(field),
            help,
        }
    }
}

enum Screen {
    Add {
        found: Option<(String, String)>,
        status: Option<(String, u32)>,
        pick: bool,
        enabled: bool,
        offers: OfferContext,
    },
    Preset {
        preset: Preset,
        offers: OfferContext,
    },
    Edit {
        site: Box<Site>,
        credentials: Vec<Credential>,
        sign_in: bool,
    },
}

impl Screen {
    fn new(form: &Form, catalog: Option<&Catalog>, colors: crate::appearance::Palette) -> Self {
        let engine = form
            .engine()
            .and_then(|kind| catalog?.engines.iter().find(|e| e.engine == kind));
        match &form.mode {
            Mode::Add => {
                let address = form.text(Field::Address).trim();
                let found = match &form.detection {
                    DetectionState::Found(found) => Some((
                        account_engine_label(&found.engine).into(),
                        address.to_string(),
                    )),
                    _ => None,
                };
                let status = match &form.detection {
                    DetectionState::Pending => {
                        Some(("Looking for the site…".into(), colors.muted_foreground))
                    }
                    DetectionState::Error(message) => Some((message.clone(), colors.destructive)),
                    _ => None,
                };
                Self::Add {
                    found,
                    status,
                    pick: matches!(form.detection, DetectionState::Unknown(_)),
                    enabled: form.engine().is_some() && !address.is_empty(),
                    offers: OfferContext::new(engine),
                }
            }
            Mode::Preset(preset) => Self::Preset {
                preset: preset.clone(),
                offers: OfferContext::new(engine),
            },
            Mode::Edit(site) => Self::Edit {
                site: Box::new(site.clone()),
                credentials: form
                    .fields()
                    .into_iter()
                    .map(|field| Credential::for_field(field, form, site))
                    .collect(),
                sign_in: form.sign_in_available(),
            },
        }
    }
}

impl Gallery {
    pub(in crate::app) fn draw_account_editor(&mut self, cx: &mut Cx2d, viewport: Rect) {
        let colors = self.palette();
        let Some(form) = self.accounts.form.as_ref() else {
            return;
        };
        let screen = Screen::new(form, self.accounts.catalog.as_ref(), colors);
        let busy = self.accounts.busy;
        let error = self.accounts.error.clone();
        let scroll = self.accounts.scroll;
        let mut editor = Editor {
            viewport,
            help: self.accounts.editor.help,
            hover_help: self.accounts.editor.hover_help,
            ..Default::default()
        };
        let x = viewport.pos.x;
        let start = viewport.pos.y - scroll;
        let w = viewport.size.x;
        let mut row = rect(x, start, w, 36.);
        let edge = self.edge_frame(viewport);
        cx.begin_turtle(
            Walk {
                abs_pos: Some(viewport.pos),
                width: Size::Fixed(w),
                height: Size::Fixed((edge.pos.y + edge.size.y - viewport.pos.y).max(0.)),
                ..Default::default()
            },
            Layout::default(),
        );
        let end = match screen {
            Screen::Add {
                found,
                status,
                pick,
                enabled,
                offers,
            } => {
                let button = rect(x + (w - 85.).max(0.), start, 85.0_f64.min(w), 36.);
                let field = rect(x, start, w - button.size.x - 8., 36.);
                self.account_field(cx, &mut editor, field, Field::Address);
                self.account_button(
                    cx,
                    &mut editor,
                    button,
                    if busy { "Adding…" } else { "Add" },
                    Action::Add,
                    enabled && !busy,
                );
                row.pos.y += 52.;
                if let Some((text, color)) = status {
                    row.pos.y += wrapped(cx, &mut self.counter, row.pos, w, color, &text) + 12.;
                }
                if let Some((engine, address)) = found {
                    let features = if offers.features.is_empty() {
                        "Browse in Explore".into()
                    } else {
                        offers.features.join(" · ")
                    };
                    row.pos.y = self.account_site_head(cx, row, &address, &engine, &features);
                }
                if pick {
                    row.pos.y += wrapped(
                        cx,
                        &mut self.counter,
                        row.pos,
                        w,
                        colors.muted_foreground,
                        "GoonCave did not recognize this site. Which engine does it run?",
                    ) + 4.;
                    let engine = rect(x, row.pos.y, w, 32.);
                    self.account_surface(cx, engine, colors.button);
                    editor.engine = within(viewport, engine).then_some(engine);
                    row.pos.y += 44.;
                }
                let lines = offers.lines(false);
                if !lines.is_empty() {
                    row.pos.y = self.account_offers(cx, row, &lines) + 16.;
                }
                if let Some(error) = &error {
                    row.pos.y +=
                        wrapped(cx, &mut self.counter, row.pos, w, colors.destructive, error) + 16.;
                }
                let (suggestions, end) = self.draw_account_suggestions(cx, row);
                if !busy {
                    for (bounds, index) in suggestions {
                        if let Some(preset) = self.accounts.catalog.as_ref().and_then(|c| c.presets.get(index)) {
                            editor.add_control(bounds, Action::Preset(index), &crate::accounts::form::preset_name(preset), None);
                        }
                    }
                }
                end
            }
            Screen::Preset { preset, offers } => {
                let name = crate::accounts::form::preset_name(&preset);
                let caption = format!(
                    "{} · {}",
                    host(&preset.base_url),
                    account_engine_label(&preset.engine)
                );
                row.pos.y = self.account_site_head(cx, row, &preset.base_url, name, &caption);
                row.pos.y = self.account_offers(cx, row, &offers.lines(true)) + 16.;
                row.pos.y += wrapped(
                    cx,
                    &mut self.counter,
                    row.pos,
                    w,
                    colors.muted_foreground,
                    "Your credentials go on the site's page, which opens next.",
                ) + 16.;
                if let Some(error) = &error {
                    row.pos.y +=
                        wrapped(cx, &mut self.counter, row.pos, w, colors.destructive, error) + 16.;
                }
                let label = if busy {
                    "Adding…".into()
                } else {
                    format!("Add {name}")
                };
                row.size.x = w.min(measure(cx, &mut self.counter, &label) + 58.);
                self.account_button(cx, &mut editor, row, &label, Action::Add, !busy);
                row.pos.y + row.size.y
            }
            Screen::Edit {
                site,
                credentials,
                sign_in,
            } => {
                if let Some(error) = &error {
                    row.pos.y +=
                        wrapped(cx, &mut self.counter, row.pos, w, colors.destructive, error) + 16.;
                }
                self.account_edit_body(cx, &mut editor, row, &site, &credentials, sign_in, busy)
            }
        };
        self.draw_account_help(cx, &mut editor);
        cx.end_turtle();
        editor.content_height = (end - start + 16.).max(0.);
        self.accounts.editor = editor;
    }

    fn draw_account_help(&mut self, cx: &mut Cx2d, editor: &mut Editor) {
        let Some(active) = editor.help.or(editor.hover_help) else {
            return;
        };
        let viewport = editor.viewport;
        let Some(&(anchor, _, text)) = editor.help_targets.iter().find(|(anchor, action, _)| {
            *action == active && viewport.contains(anchor.pos + anchor.size * 0.5)
        }) else {
            return;
        };
        let padding = if editor.help.is_some() { 16. } else { 8. };
        let width: f64 = if editor.help.is_some() { 256. } else { 320. };
        let width = width.min(viewport.size.x);
        let lines = chrome::notice_lines(text, (width - 2. * padding).max(1.), |text| {
            measure(cx, &mut self.counter, text)
        });
        let height = (2. * padding + 20. * lines.len() as f64).min(viewport.size.y);
        let x = (anchor.pos.x + (anchor.size.x - width) * 0.5)
            .clamp(viewport.pos.x, viewport.pos.x + viewport.size.x - width);
        let bottom = viewport.pos.y + viewport.size.y;
        let below = anchor.pos.y + anchor.size.y + 4.;
        let y = if below + height <= bottom {
            below
        } else {
            anchor.pos.y - 4. - height
        }
        .clamp(viewport.pos.y, bottom - height);
        let bounds = rect(x, y, width, height);
        editor.help_panel = Some(bounds);
        let colors = self.palette();
        self.suggestion_surface.color = Vec4f::from_u32(colors.popover);
        self.suggestion_surface.draw_abs(cx, bounds);
        for (i, text) in lines.into_iter().enumerate() {
            line(
                cx,
                &mut self.counter,
                dvec2(x + padding, y + padding + 20. * i as f64),
                colors.foreground,
                text,
            );
        }
    }

    fn account_surface(&mut self, cx: &mut Cx2d, bounds: Rect, color: u32) {
        self.capsule.color = Vec4f::from_u32(color);
        self.capsule.draw_abs(cx, bounds);
    }

    fn account_field(&mut self, cx: &mut Cx2d, editor: &mut Editor, bounds: Rect, field: Field) {
        let colors = self.palette();
        self.account_surface(cx, bounds, colors.button);
        editor.set_field(field, bounds);
    }

    fn account_button(
        &mut self,
        cx: &mut Cx2d,
        editor: &mut Editor,
        bounds: Rect,
        label: &str,
        action: Action,
        enabled: bool,
    ) {
        let colors = self.palette();
        let ink = if !enabled {
            colors.muted_foreground
        } else if action == Action::Remove {
            colors.destructive
        } else {
            colors.foreground
        };
        self.account_surface(
            cx,
            bounds,
            if enabled {
                colors.button
            } else {
                colors.section
            },
        );
        let add = action == Action::Add;
        let icon_space = if add { 22. } else { 0. };
        let help_space = if action == Action::RefreshTags {
            18.
        } else {
            0.
        };
        let w = measure(cx, &mut self.counter, label) + icon_space + help_space;
        let x = (bounds.size.x - w).max(0.) / 2.;
        if add {
            chrome::glyph(
                cx,
                &mut self.account_plus_icon,
                bounds.pos + dvec2(x, (bounds.size.y - 16.) / 2.),
                16.,
                ink,
            );
        }
        line(
            cx,
            &mut self.counter,
            bounds.pos + dvec2(x + icon_space, (bounds.size.y - 20.) / 2.),
            ink,
            label,
        );
        if enabled {
            editor.add_control(bounds, action, label, None);
        }
    }

    fn account_site_head(
        &mut self,
        cx: &mut Cx2d,
        row: Rect,
        address: &str,
        name: &str,
        detail: &str,
    ) -> f64 {
        let colors = self.palette();
        let x = row.pos.x;
        let y = row.pos.y;
        self.draw_account_logo(cx, address, rect(x, y + 4., 40., 40.));
        line(
            cx,
            &mut self.empty_text,
            dvec2(x + 52., y + 2.),
            colors.foreground,
            name,
        );
        let height = wrapped(
            cx,
            &mut self.counter,
            dvec2(x + 52., y + 27.),
            row.size.x - 52.,
            colors.muted_foreground,
            detail,
        );
        y + (27. + height).max(48.) + 16.
    }

    fn account_offers(&mut self, cx: &mut Cx2d, row: Rect, offers: &[(OfferIcon, String)]) -> f64 {
        let colors = self.palette();
        let mut y = row.pos.y;
        let x = row.pos.x;
        for (index, (icon, text)) in offers.iter().enumerate() {
            let lines = chrome::notice_lines(text, row.size.x - 60., |s| {
                measure(cx, &mut self.counter, s)
            });
            let h = 26. + lines.len() as f64 * 20.;
            self.draw_account_segment(
                cx,
                rect(x, y, row.size.x, h),
                Face::stacked(index, offers.len()),
            );
            let icon = match icon {
                OfferIcon::Browse => &mut self.eye_icon,
                OfferIcon::Key => &mut self.account_key_icon,
                OfferIcon::SignIn => &mut self.account_heart_icon,
            };
            chrome::glyph(
                cx,
                icon,
                dvec2(x + 16., y + (h - 16.) / 2.),
                16.,
                colors.muted_foreground,
            );
            for (i, label) in lines.into_iter().enumerate() {
                line(
                    cx,
                    &mut self.counter,
                    dvec2(x + 45., y + 13. + i as f64 * 20.),
                    colors.foreground,
                    label,
                );
            }
            y += h + if index + 1 == offers.len() { 0. } else { 2. };
        }
        y
    }

    fn account_edit_body(
        &mut self,
        cx: &mut Cx2d,
        editor: &mut Editor,
        start: Rect,
        site: &Site,
        credentials: &[Credential],
        sign_in: bool,
        busy: bool,
    ) -> f64 {
        let colors = self.palette();
        let x = start.pos.x;
        let w = start.size.x;
        let mut y = start.pos.y;
        let sub = format!(
            "{} · {}",
            host(&site.base_url),
            account_engine_label(&site.engine)
        );
        self.draw_account_logo(cx, &site.base_url, rect(x, y, 40., 40.));
        let test = rect(x + w - 42., y + 4., 42., 32.);
        self.account_surface(cx, test, colors.button);
        chrome::glyph(
            cx,
            &mut self.refresh_icon,
            test.pos + dvec2(13., 8.),
            16.,
            if busy {
                colors.muted_foreground
            } else {
                colors.foreground
            },
        );
        if !busy {
            editor.add_control(test, Action::Test, "Check site access", None);
        }
        let title_height = wrapped(
            cx,
            &mut self.counter,
            dvec2(x + 52., y + 10.),
            w - 106.,
            colors.muted_foreground,
            &sub,
        );
        y += (title_height + 12.).max(40.) + 12.;
        let access = [
            Some(("Browse in Explore", &site.access.read)),
            site.access
                .favorites
                .as_ref()
                .map(|state| ("Favorites", state)),
            site.access.login.as_ref().map(|state| ("Sign-in", state)),
        ];
        let access_count = access.iter().flatten().count();
        for (index, (title, state)) in access.into_iter().flatten().enumerate() {
            let summary = state
                .message
                .as_deref()
                .unwrap_or(match state.state.as_str() {
                    "ok" => "Available",
                    "missing" => "Credentials needed",
                    "untested" => "Check access",
                    _ => "Unavailable",
                });
            let desc =
                chrome::notice_lines(summary, w - 65., |s| measure(cx, &mut self.counter, s));
            let h = 44. + desc.len() as f64 * 20.;
            self.draw_account_segment(cx, rect(x, y, w, h), Face::stacked(index, access_count));
            let ok = state.state == "ok";
            let icon = if ok {
                &mut self.success_icon
            } else {
                &mut self.account_warning_icon
            };
            chrome::glyph(
                cx,
                icon,
                dvec2(x + 16., y + (h - 16.) / 2.),
                16.,
                if ok { colors.success } else { colors.primary },
            );
            line(
                cx,
                &mut self.info_label,
                dvec2(x + 44., y + 12.),
                colors.foreground,
                title,
            );
            for (i, label) in desc.into_iter().enumerate() {
                line(
                    cx,
                    &mut self.counter,
                    dvec2(x + 44., y + 34. + 20. * i as f64),
                    colors.muted_foreground,
                    label,
                );
            }
            y += h + 2.;
        }
        if !credentials.is_empty() || sign_in {
            y += 22.;
            line(
                cx,
                &mut self.info_label,
                dvec2(x, y),
                colors.foreground,
                "Credentials",
            );
            y += 26.;
            if site.engine == "furaffinity" && !sign_in {
                y += wrapped(
                    cx,
                    &mut self.counter,
                    dvec2(x, y),
                    w.min(448.),
                    colors.primary,
                    FA_WARNING,
                ) + 10.;
            }
            let width = w.min(448.);
            let mut fields = credentials.iter().peekable();
            while let Some(field) = fields.next() {
                if field.field == Field::CookieA
                    && fields
                        .peek()
                        .is_some_and(|field| field.field == Field::CookieB)
                {
                    let half = (width - 16.) / 2.;
                    let left =
                        self.account_credential(cx, editor, rect(x, y, half, 32.), field, busy);
                    let right = self.account_credential(
                        cx,
                        editor,
                        rect(x + half + 16., y, half, 32.),
                        fields.next().unwrap(),
                        busy,
                    );
                    y = left.max(right);
                } else {
                    y = self.account_credential(cx, editor, rect(x, y, width, 32.), field, busy);
                }
            }
            let mut action_x = x;
            if !credentials.is_empty() {
                self.account_button(
                    cx,
                    editor,
                    rect(action_x, y, 132., 32.),
                    "Save and check",
                    Action::Save,
                    !busy,
                );
                action_x += 142.;
            }
            if sign_in {
                let name = site.browser_sign_in.as_deref().unwrap_or(&site.name);
                let label = format!("Sign in to {name}");
                let width = measure(cx, &mut self.counter, &label) + 30.;
                if action_x + width > x + w && action_x != x {
                    action_x = x;
                    y += 40.;
                }
                self.account_button(
                    cx,
                    editor,
                    rect(action_x, y, width.min(w), 32.),
                    &label,
                    Action::SignIn,
                    !busy,
                );
            }
            y += 32.;
        }
        y += 24.;
        line(
            cx,
            &mut self.info_label,
            dvec2(x, y),
            colors.foreground,
            "Options",
        );
        y += 26.;
        y = self.account_options(cx, editor, rect(x, y, w, 32.), site, busy) + 24.;
        let label = "Re-fetch tags";
        let refresh_width = (measure(cx, &mut self.counter, label) + 44.).min(w);
        let refresh = rect(x, y, refresh_width, 32.);
        let progress = self.site_refresh.line(&site.id);
        let running = progress.as_ref().is_some_and(|(_, running)| *running);
        self.account_button(
            cx,
            editor,
            refresh,
            label,
            Action::RefreshTags,
            !busy && !running,
        );
        let dot = rect(x + refresh_width - 23., y + 8.5, 15., 15.);
        self.account_surface(cx, dot, colors.primary);
        line(
            cx,
            &mut self.empty_label,
            dot.pos + dvec2(4., 0.),
            colors.primary_foreground,
            "?",
        );
        editor.add_help(
            rect(dot.pos.x - 3., y, 21., 32.),
            Action::RefreshHelp,
            REFRESH_HELP,
        );

        let delete_width = 100.0_f64.min(w);
        let delete_x = if refresh_width + 8. + delete_width <= w {
            x + refresh_width + 8.
        } else {
            y += 40.;
            x
        };
        self.account_button(
            cx,
            editor,
            rect(delete_x, y, delete_width, 32.),
            "Delete site",
            Action::Remove,
            !busy,
        );
        y += 32.;
        if let Some((message, running)) = progress {
            y += 8.;
            let stop_width = 64.;
            let text_width = measure(cx, &mut self.counter, &message);
            let stop_x = if running && text_width + 12. + stop_width <= w {
                line(
                    cx,
                    &mut self.counter,
                    dvec2(x, y + 6.),
                    colors.muted_foreground,
                    &message,
                );
                x + text_width + 12.
            } else {
                y += wrapped(
                    cx,
                    &mut self.counter,
                    dvec2(x, y),
                    w,
                    colors.muted_foreground,
                    &message,
                );
                if running {
                    y += 8.;
                }
                x
            };
            if running {
                self.account_button(
                    cx,
                    editor,
                    rect(stop_x, y, stop_width.min(w), 32.),
                    "Stop",
                    Action::StopRefresh,
                    true,
                );
                y += 32.;
            }
        }
        y
    }

    fn account_options(
        &mut self,
        cx: &mut Cx2d,
        editor: &mut Editor,
        rows: Rect,
        site: &Site,
        busy: bool,
    ) -> f64 {
        let colors = self.palette();
        let options = [
            (
                "Show in Explore and sync",
                site.enabled,
                Action::ToggleEnabled,
                None,
            ),
            (
                "Automatic sync",
                site.site_auto_sync_midnight,
                Action::ToggleAutomatic,
                Some(Setting::Automatic),
            ),
            (
                "Delete locally also unfavorites remotely",
                site.site_reverse_sync_enabled,
                Action::ToggleReverse,
                Some(Setting::Reverse),
            ),
        ];
        let x = rows.pos.x;
        let mut y = rows.pos.y;
        for (index, (label, checked, action, help)) in options.into_iter().enumerate() {
            let text_x = x + 81.;
            let text_width = (rows.size.x - 98.).max(1.);
            let help_width = if help.is_some() { 22. } else { 0. };
            let lines = chrome::notice_lines(label, (text_width - help_width).max(1.), |text| {
                measure(cx, &mut self.counter, text)
            });
            let text_height = lines.len() as f64 * 20.;
            let control_height = text_height.max(32.);
            let height = control_height + 26.;
            let row = rect(x, y, rows.size.x, height);
            self.draw_account_segment(cx, row, Face::stacked(index, options.len()));
            let track = rect(x + 17., y + 13. + (control_height - 32.) / 2., 52., 32.);
            let track_ink = if busy {
                colors.muted_foreground
            } else {
                colors.primary
            };
            self.account_surface(cx, track, if checked { track_ink } else { colors.input });
            if !checked {
                self.account_surface(
                    cx,
                    rect(track.pos.x + 2., track.pos.y + 2., 48., 28.),
                    colors.button,
                );
            }
            let knob = if checked {
                rect(track.pos.x + 24., track.pos.y + 4., 24., 24.)
            } else {
                rect(track.pos.x + 8., track.pos.y + 8., 16., 16.)
            };
            self.account_surface(
                cx,
                knob,
                if checked {
                    colors.primary_foreground
                } else if busy {
                    colors.input
                } else {
                    colors.muted_foreground
                },
            );
            let text_y = y + 13. + (control_height - text_height) / 2.;
            for (i, text) in lines.iter().enumerate() {
                line(
                    cx,
                    &mut self.counter,
                    dvec2(text_x, text_y + 20. * i as f64),
                    colors.foreground,
                    text,
                );
            }
            if !busy {
                editor.add_control(rect(x, y, row.size.x, height), action, label, Some(checked));
            }
            if let Some(setting) = help {
                let last = lines.last().copied().unwrap_or_default();
                let dot_x = text_x + measure(cx, &mut self.counter, last) + 5.5;
                let dot_y = text_y + (lines.len().saturating_sub(1)) as f64 * 20. + 3.;
                let dot = rect(dot_x, dot_y, 15., 15.);
                self.account_surface(cx, dot, colors.primary);
                line(
                    cx,
                    &mut self.empty_label,
                    dot.pos + dvec2(4., 0.),
                    colors.primary_foreground,
                    "?",
                );
                editor.add_help(
                    rect(dot_x - 3., dot_y - 4., 21., 23.),
                    Action::OptionHelp(setting),
                    setting.help(),
                );
            }
            y += height + if index + 1 < options.len() { 2. } else { 0. };
        }
        y
    }

    fn account_credential(
        &mut self,
        cx: &mut Cx2d,
        editor: &mut Editor,
        row: Rect,
        field: &Credential,
        busy: bool,
    ) -> f64 {
        let colors = self.palette();
        let w = row.size.x;
        let x = row.pos.x;
        let mut y = row.pos.y;
        let text = if field.saved {
            format!("{} · saved", field.label)
        } else {
            field.label.into()
        };
        line(
            cx,
            &mut self.counter,
            dvec2(x, y),
            colors.muted_foreground,
            &text,
        );
        let mut right = measure(cx, &mut self.counter, &text) + 8.;
        if field.saved {
            if right + 32. > w {
                right = 0.;
                y += 20.;
            }
            let reset = rect(x + right, y - 2., 32., 24.);
            line(
                cx,
                &mut self.empty_label,
                reset.pos + dvec2(0., 4.),
                if busy {
                    colors.muted_foreground
                } else {
                    colors.destructive
                },
                "clear",
            );
            if !busy {
                editor.add_control(reset, Action::Clear(field.field), &format!("Clear {}", field.label), None);
            }
            right += reset.size.x + 4.;
        }
        if field.help.is_some() && right + 20. > w {
            right = 0.;
            y += 20.;
        }
        if let Some(text) = field.help {
            let help = rect(x + right, y - 1., 20., 20.);
            self.account_surface(
                cx,
                rect(help.pos.x + 3., help.pos.y + 3., 14., 14.),
                colors.primary,
            );
            line(
                cx,
                &mut self.empty_label,
                help.pos + dvec2(7., 1.),
                colors.primary_foreground,
                "?",
            );
            editor.add_help(help, Action::Help(field.field), text);
        }
        y += 24.;
        self.account_field(cx, editor, rect(x, y, w, 32.), field.field);
        y += 32.;
        if !field.hint.is_empty() {
            y += 4.
                + wrapped(
                    cx,
                    &mut self.empty_label,
                    dvec2(x, y + 4.),
                    w,
                    colors.muted_foreground,
                    field.hint,
                );
        }
        y + 8.
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn editor_places_only_fully_visible_fields_and_rejects_taps_outside_viewport() {
        let frame = rect(16., 100., 358., 330.);
        let mut editor = Editor {
            viewport: frame,
            targets: vec![
                (rect(16., 76., 116., 36.), Action::Add),
                (rect(16., 210., 20., 20.), Action::Help(Field::CookieA)),
            ],
            ..Default::default()
        };
        editor.set_field(Field::Address, rect(16., 70., 300., 36.));
        editor.set_field(Field::CookieB, rect(200., 390., 150., 32.));
        assert_eq!(editor.field(Field::Address), None);
        assert!(editor.field(Field::CookieB).is_some());
        assert_eq!(editor.tap(dvec2(20., 90.)), None);
        assert_eq!(editor.tap(dvec2(20., 108.)), Some(Action::Add));
        assert_eq!(
            editor.tap(dvec2(20., 216.)),
            Some(Action::Help(Field::CookieA))
        );
    }
    #[test]
    fn options_help_takes_priority_over_the_switch_and_shares_one_open_topic() {
        let bounds = rect(16., 100., 358., 200.);
        let row = rect(16., 100., 358., 58.);
        let help = rect(193., 116., 21., 23.);
        let mut editor = Editor {
            viewport: bounds,
            targets: vec![(row, Action::ToggleAutomatic)],
            ..Default::default()
        };
        let automatic = Action::OptionHelp(Setting::Automatic);
        editor.add_help(help, automatic, Setting::Automatic.help());
        assert_eq!(editor.tap(dvec2(164., 125.)), Some(Action::ToggleAutomatic));
        let on_help = dvec2(200., 125.);
        assert_eq!(editor.tap(on_help), Some(automatic));
        assert_eq!(editor.hover_help(Some(on_help)), (true, true));
        assert_eq!(editor.hover_help, Some(automatic));
        assert_eq!(editor.hover_help(Some(on_help)), (true, false));
        assert_eq!(editor.hover_help(None), (false, true));

        editor.toggle_help(automatic);
        editor.help_panel = Some(rect(100., 145., 256., 60.));
        assert!(!editor.help_consumes_tap(on_help, on_help));
        let inside = dvec2(130., 170.);
        assert!(editor.help_consumes_tap(inside, inside));
        assert_eq!(editor.help, Some(automatic));
        let outside = dvec2(45., 125.);
        assert!(editor.help_consumes_tap(outside, outside));
        assert_eq!(editor.help, None);
        assert!(!editor.help_consumes_tap(outside, outside));

        editor.toggle_help(Action::Help(Field::Username));
        editor.toggle_help(Action::RefreshHelp);
        assert_eq!(editor.help, Some(Action::RefreshHelp));
        editor.toggle_help(Action::RefreshHelp);
        assert_eq!(editor.help, None);
    }
}
