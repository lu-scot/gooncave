use super::*;
use crate::app::accounts::list::{content, Face};
use crate::app::{chrome, tags};
use serde_json::Value;

mod render;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
pub(in crate::app) enum ShortcutAction {
    Prev,
    Next,
    Close,
    Fullscreen,
    PlayPause,
    VoteUp,
    VoteDown,
    Favorite,
    Delete,
    DialogConfirm,
    DialogCancel,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::app) enum Context {
    Detail,
    Dialog,
}

const ACTIONS: [(ShortcutAction, &str, &str, &str); 11] = [
    (ShortcutAction::Prev, "prev", "Previous file", "ArrowLeft"),
    (ShortcutAction::Next, "next", "Next file", "ArrowRight"),
    (
        ShortcutAction::Close,
        "close",
        "Close / leave fullscreen",
        "Escape",
    ),
    (
        ShortcutAction::Fullscreen,
        "fullscreen",
        "Toggle fullscreen",
        "f",
    ),
    (
        ShortcutAction::PlayPause,
        "playPause",
        "Play / pause video",
        " ",
    ),
    (
        ShortcutAction::VoteUp,
        "voteUp",
        "Give a star (Library) or vote up (Explore)",
        "+",
    ),
    (
        ShortcutAction::VoteDown,
        "voteDown",
        "Vote down (Explore posts)",
        "-",
    ),
    (
        ShortcutAction::Favorite,
        "favorite",
        "Favorite / remove favorite",
        "Enter",
    ),
    (ShortcutAction::Delete, "delete", "Delete file", "Delete"),
    (
        ShortcutAction::DialogConfirm,
        "dialogConfirm",
        "Confirm dialog",
        "Enter",
    ),
    (
        ShortcutAction::DialogCancel,
        "dialogCancel",
        "Dismiss dialog",
        "Delete",
    ),
];

impl ShortcutAction {
    fn context(self) -> Context {
        if (self as usize) < ShortcutAction::DialogConfirm as usize {
            Context::Detail
        } else {
            Context::Dialog
        }
    }

    fn label(self) -> &'static str {
        ACTIONS[self as usize].2
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::app) struct Bindings([String; 11]);

impl Default for Bindings {
    fn default() -> Self {
        Self(ACTIONS.map(|(_, _, _, key)| key.to_owned()))
    }
}

impl Bindings {
    pub(in crate::app) fn event_action(
        &self,
        key: &KeyEvent,
        context: Context,
    ) -> Option<ShortcutAction> {
        self.action(&key_name(key)?, context)
    }

    fn from_value(value: &Value) -> Self {
        let mut bindings = Self::default();
        for (action, name, _, _) in ACTIONS {
            if let Some(key) = value.get(name).and_then(Value::as_str).filter(|key| {
                !key.is_empty() && !(action == ShortcutAction::Fullscreen && *key == " ")
            }) {
                bindings.0[action as usize] = key.to_owned();
            }
        }
        bindings
    }

    fn value(&self) -> Value {
        Value::Object(
            ACTIONS
                .iter()
                .map(|(action, name, _, _)| {
                    (
                        (*name).to_owned(),
                        Value::String(self.0[*action as usize].clone()),
                    )
                })
                .collect(),
        )
    }

    fn action(&self, key: &str, context: Context) -> Option<ShortcutAction> {
        ACTIONS
            .iter()
            .find(|(action, _, _, _)| {
                action.context() == context && self.0[*action as usize] == key
            })
            .map(|(action, _, _, _)| *action)
    }

    fn conflicts(&self, action: ShortcutAction) -> Vec<ShortcutAction> {
        ACTIONS
            .iter()
            .map(|(other, _, _, _)| *other)
            .filter(|other| {
                *other != action
                    && other.context() == action.context()
                    && self.0[*other as usize] == self.0[action as usize]
            })
            .collect()
    }
}

fn display_key(key: &str) -> String {
    match key {
        " " => "Space".into(),
        "ArrowLeft" => "←".into(),
        "ArrowRight" => "→".into(),
        "ArrowUp" => "↑".into(),
        "ArrowDown" => "↓".into(),
        "Escape" => "Esc".into(),
        "Delete" => "Del".into(),
        key if key.chars().count() == 1 => key.to_uppercase(),
        key => key.to_owned(),
    }
}

/// Converts native key codes to the same single-key strings stored by the web client.
fn key_name(key: &KeyEvent) -> Option<String> {
    if key.modifiers.control || key.modifiers.logo || key.modifiers.alt {
        return None;
    }
    use KeyCode::*;
    let shifted = key.modifiers.shift;
    let name = match key.key_code {
        Escape | Back => "Escape",
        ReturnKey | NumpadEnter => "Enter",
        Delete => "Delete",
        Backspace => "Backspace",
        Space => " ",
        ArrowLeft => "ArrowLeft",
        ArrowRight => "ArrowRight",
        ArrowUp => "ArrowUp",
        ArrowDown => "ArrowDown",
        Home => "Home",
        End => "End",
        PageUp => "PageUp",
        PageDown => "PageDown",
        Insert => "Insert",
        NumpadAdd => "+",
        NumpadSubtract => "-",
        NumpadMultiply => "*",
        NumpadDivide => "/",
        NumpadDecimal => ".",
        NumpadEquals => "=",
        Minus => {
            if shifted {
                "_"
            } else {
                "-"
            }
        }
        Equals => {
            if shifted {
                "+"
            } else {
                "="
            }
        }
        Backtick => {
            if shifted {
                "~"
            } else {
                "`"
            }
        }
        LBracket => {
            if shifted {
                "{"
            } else {
                "["
            }
        }
        RBracket => {
            if shifted {
                "}"
            } else {
                "]"
            }
        }
        Semicolon => {
            if shifted {
                ":"
            } else {
                ";"
            }
        }
        Quote => {
            if shifted {
                "\""
            } else {
                "'"
            }
        }
        Backslash => {
            if shifted {
                "|"
            } else {
                "\\"
            }
        }
        Comma => {
            if shifted {
                "<"
            } else {
                ","
            }
        }
        Period => {
            if shifted {
                ">"
            } else {
                "."
            }
        }
        Slash => {
            if shifted {
                "?"
            } else {
                "/"
            }
        }
        F1 | F2 | F3 | F4 | F5 | F6 | F7 | F8 | F9 | F10 | F11 | F12 => {
            return Some(format!("{:?}", key.key_code))
        }
        code => {
            let name = format!("{code:?}");
            let suffix = name.strip_prefix("Key").filter(|s| s.len() == 1)?;
            let letter = suffix.as_bytes()[0] as char;
            if letter.is_ascii_digit() && shifted {
                let symbols = ")!@#$%^&*(";
                return symbols
                    .chars()
                    .nth(letter.to_digit(10)? as usize)
                    .map(|c| c.to_string());
            }
            return Some(
                if shifted {
                    letter.to_ascii_uppercase()
                } else {
                    letter.to_ascii_lowercase()
                }
                .to_string(),
            );
        }
    };
    Some(name.into())
}

pub(in crate::app) enum Job {
    Read,
    Save(Bindings),
}

impl Job {
    pub(in crate::app) async fn run(self, db: &Database) -> Result<Bindings, String> {
        let value = match self {
            Self::Read => {
                db.call(|c| gooncave_core::read_settings(c, "shortcuts"))
                    .await
            }
            Self::Save(bindings) => {
                apply_settings(db, "shortcuts".into(), json!({"bindings":bindings.value()})).await
            }
        }
        .map_err(|error| error.to_string())?;
        Ok(Bindings::from_value(&value["bindings"]))
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Control {
    Back,
    Binding(ShortcutAction),
    Reset,
    Navigate(usize),
}

#[derive(Default)]
pub(in crate::app) struct Shortcuts {
    pub(in crate::app) open: bool,
    bindings: Bindings,
    token: u64,
    busy: bool,
    capturing: Option<ShortcutAction>,
    error: Option<String>,
    controls: Vec<(Rect, Control)>,
    focus: Option<Control>,
    scroll: f64,
    overflow: f64,
    drag: Option<f64>,
    viewport: Option<Rect>,
}

impl Gallery {
    pub(in crate::app) fn shortcut_action(
        &self,
        key: &KeyEvent,
        context: Context,
    ) -> Option<ShortcutAction> {
        self.settings.shortcuts.bindings.event_action(key, context)
    }

    pub(in crate::app) fn shortcuts_request(&mut self, cx: &Cx, job: Job) {
        let state = &mut self.settings.shortcuts;
        if state.busy {
            return;
        }
        state.busy = true;
        state.error = None;
        state.token = state.token.wrapping_add(1);
        let token = state.token;
        self.request(cx, Request::Shortcuts(token, job));
    }

    pub(in crate::app) fn shortcuts_reply(
        &mut self,
        cx: &mut Cx,
        token: u64,
        result: Result<Bindings, String>,
    ) {
        let state = &mut self.settings.shortcuts;
        if state.token != token {
            return;
        }
        state.busy = false;
        match result {
            Ok(bindings) => state.bindings = bindings,
            Err(error) => state.error = Some(error),
        }
        self.area.redraw(cx);
    }

    pub(in crate::app) fn open_shortcuts(&mut self, cx: &mut Cx) {
        let state = &mut self.settings.shortcuts;
        state.open = true;
        state.capturing = None;
        state.focus = None;
        state.scroll = 0.;
        self.shortcuts_request(cx, Job::Read);
        cx.set_key_focus(self.area);
        self.area.redraw(cx);
    }

    pub(in crate::app) fn dismiss_shortcuts(&mut self, cx: &mut Cx) {
        if self.settings.shortcuts.capturing.take().is_some() {
            self.area.redraw(cx);
        } else {
            self.close_shortcuts(cx);
        }
    }

    pub(in crate::app) fn close_shortcuts(&mut self, cx: &mut Cx) {
        self.settings.shortcuts.open = false;
        self.settings.shortcuts.capturing = None;
        cx.set_key_focus(self.area);
        self.area.redraw(cx);
    }

    fn shortcut_control(&mut self, cx: &mut Cx, control: Control) {
        let state = &mut self.settings.shortcuts;
        if state.busy {
            return;
        }
        state.capturing = None;
        match control {
            Control::Back => self.close_shortcuts(cx),
            Control::Navigate(index) => {
                self.close_shortcuts(cx);
                cx.action(RootAction::Navigate(index));
            }
            Control::Binding(action) => state.capturing = Some(action),
            Control::Reset => self.shortcuts_request(cx, Job::Save(Bindings::default())),
        }
        self.area.redraw(cx);
    }

    pub(in crate::app) fn shortcuts_input(&mut self, cx: &mut Cx, event: &Event) {
        let state = &mut self.settings.shortcuts;
        if let (Some(action), Event::KeyDown(key)) = (state.capturing, event) {
            if !key.is_repeat {
                if let Some(name) = key_name(key) {
                    let mut bindings = state.bindings.clone();
                    bindings.0[action as usize] = name;
                    state.capturing = None;
                    self.shortcuts_request(cx, Job::Save(bindings));
                }
            }
            self.area.redraw(cx);
            return;
        }
        let control = match event {
            Event::Scroll(e) => {
                state.scroll = (state.scroll + e.scroll.y).clamp(0., state.overflow);
                None
            }
            Event::KeyDown(e) if e.key_code == KeyCode::Tab => {
                let n = state.controls.len();
                if n != 0 {
                    let current = state
                        .controls
                        .iter()
                        .position(|(_, control)| Some(*control) == state.focus);
                    let next = if e.modifiers.shift {
                        (current.unwrap_or(0) + n - 1) % n
                    } else {
                        (current.unwrap_or(n - 1) + 1) % n
                    };
                    state.focus = Some(state.controls[next].1);
                    if let Some(viewport) = state
                        .viewport
                        .filter(|_| !matches!(state.controls[next].1, Control::Navigate(_)))
                    {
                        let row = state.controls[next].0;
                        if row.pos.y < viewport.pos.y {
                            state.scroll = (state.scroll + row.pos.y - viewport.pos.y)
                                .clamp(0., state.overflow);
                        } else if row.pos.y + row.size.y > viewport.pos.y + viewport.size.y {
                            state.scroll = (state.scroll + row.pos.y + row.size.y
                                - viewport.pos.y
                                - viewport.size.y)
                                .clamp(0., state.overflow);
                        }
                    }
                }
                None
            }
            Event::KeyDown(e)
                if !e.is_repeat
                    && matches!(
                        e.key_code,
                        KeyCode::ReturnKey | KeyCode::NumpadEnter | KeyCode::Space
                    ) =>
            {
                state.focus
            }
            Event::FingerCancel(_) => {
                state.drag = None;
                None
            }
            _ => match event.hits(cx, self.area) {
                Hit::FingerDown(e) if e.device.is_primary_hit() => {
                    state.focus = None;
                    state.drag = Some(e.abs.y);
                    cx.set_key_focus(self.area);
                    None
                }
                Hit::FingerMove(e)
                    if e.device.is_touch() && e.move_distance() >= super::super::AXIS_THRESHOLD =>
                {
                    if let Some(last) = state.drag.replace(e.abs.y) {
                        state.scroll = (state.scroll + last - e.abs.y).clamp(0., state.overflow);
                    }
                    None
                }
                Hit::FingerUp(e) => {
                    state.drag = None;
                    if e.cancelled
                        || !e.is_over
                        || (e.abs - e.abs_start).length() >= super::super::AXIS_THRESHOLD
                    {
                        return;
                    }
                    state
                        .controls
                        .iter()
                        .find(|(r, c)| {
                            (matches!(c, Control::Navigate(_))
                                || state
                                    .viewport
                                    .is_some_and(|v| v.contains(e.abs) && v.contains(e.abs_start)))
                                && r.contains(e.abs)
                                && r.contains(e.abs_start)
                        })
                        .map(|(_, c)| *c)
                }
                _ => return,
            },
        };
        if let Some(control) = control {
            self.shortcut_control(cx, control);
        }
        self.area.redraw(cx);
    }
}

#[cfg(test)]
mod tests;
