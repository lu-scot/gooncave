use super::*;
use makepad_platform::{
    a11y,
    a11y_tree::{ActionRequest, ActionResult, Actions, Node, Role, States, Toggle},
};

#[derive(Clone, Copy)]
pub(super) enum Control {
    Back,
    Add,
    Site(usize),
    Favorites(favorites::Action),
    Help(editor::Action),
    Editor(editor::Action, Option<bool>),
    Prompt(Choice),
}

impl State {
    /// Whether `action` is the control that opened the confirmation and should take focus back.
    pub(super) fn returns_focus_to(&self, action: editor::Action) -> bool {
        self.return_focus && self.opener == Some(action)
    }

    pub(super) fn controls(&self, mut emit: impl FnMut(u64, Rect, &str, Control)) {
        if !self.open || self.busy {
            return;
        }
        if let Some(prompt) = &self.prompt {
            for (i, &(bounds, choice)) in self.choices.iter().enumerate() {
                emit(
                    LiveId::from_str_num("account_prompt_choice", i as u64).0,
                    bounds,
                    prompt.label(choice),
                    Control::Prompt(choice),
                );
            }
            return;
        }
        let back = self.title().1;
        if self.back.size.x > 0. && self.back.size.y > 0. {
            emit(
                live_id!(account_back).str_append(back).0,
                self.back,
                back,
                Control::Back,
            );
        }
        let mut visible = |key: LiveId, bounds: Rect, name: &str, control| {
            let r = bounds.clip((self.viewport.pos, self.viewport.pos + self.viewport.size));
            if r.size.x > 0. && r.size.y > 0. {
                emit(key.0, r, name, control);
            }
        };
        if let Some(form) = &self.form {
            for (bounds, action, label, checked) in &self.editor.controls {
                visible(
                    live_id!(account_editor_control).str_append(label),
                    *bounds,
                    label,
                    Control::Editor(*action, *checked),
                );
            }
            for &(bounds, action, text) in &self.editor.help_targets {
                let (key, name) = match action {
                    editor::Action::Help(field) => (
                        LiveId::from_str_num("account_field_help", field as u64),
                        format!("{}. {text}", form.label(field)),
                    ),
                    editor::Action::OptionHelp(setting) => (
                        LiveId::from_str_num("account_option_help", setting as u64),
                        text.to_owned(),
                    ),
                    editor::Action::RefreshHelp => {
                        (live_id!(account_refresh_help), text.to_owned())
                    }
                    _ => continue,
                };
                visible(key, bounds, &name, Control::Help(action));
            }
        } else if let Some(layout) = &self.layout {
            for &(bounds, action, label) in &layout.favorites {
                visible(
                    live_id!(account_favorites).str_append(label),
                    bounds,
                    label,
                    Control::Favorites(action),
                );
            }
            for &(bounds, index) in &layout.rows {
                if let Some(site) = self.sites.get(index) {
                    visible(
                        live_id!(account_site).str_append(&site.id),
                        bounds,
                        &site.name,
                        Control::Site(index),
                    );
                }
            }
            if let Some(bounds) = layout.add {
                visible(live_id!(account_add), bounds, "Add site", Control::Add);
            }
        }
    }
}

impl Gallery {
    pub(in crate::app) fn accounts_semantics(&self, out: &mut Vec<(u64, Option<u64>, Node)>) {
        if self.chrome.drawer {
            return;
        }
        let s = &self.accounts;
        let modal = match &s.prompt {
            Some(prompt) if s.open && !s.busy => Some(prompt.copy()),
            _ => None,
        };
        let parent = modal.map(|(title, message)| {
            let key = live_id!(account_prompt).0;
            let panel = a11y::semantic_rect(s.prompt_panel);
            out.push((
                key,
                None,
                Node {
                    role: Role::Dialog,
                    name: title.into(),
                    bounds: panel,
                    states: States::MODAL,
                    ..Default::default()
                },
            ));
            out.push((
                live_id!(account_prompt_message).0,
                Some(key),
                Node {
                    role: Role::StaticText,
                    name: message.into(),
                    bounds: panel,
                    ..Default::default()
                },
            ));
            key
        });
        s.controls(|key, bounds, name, control| {
            let toggle = match control {
                Control::Editor(_, Some(true)) => Toggle::On,
                Control::Editor(_, Some(false)) => Toggle::Off,
                _ => Toggle::None,
            };
            let selected = match control {
                Control::Editor(action, _) => s.returns_focus_to(action),
                _ => false,
            };
            out.push((
                key,
                parent,
                Node {
                    name: name.into(),
                    bounds: a11y::semantic_rect(bounds),
                    role: if toggle == Toggle::None { Role::Button } else { Role::Switch },
                    toggle,
                    states: States::FOCUSABLE
                        | if selected { States::SELECTED } else { States::empty() },
                    actions: Actions::PRESS | Actions::FOCUS,
                    ..Default::default()
                },
            ));
        });
    }

    pub(in crate::app) fn accounts_action(
        &mut self,
        cx: &mut Cx,
        request: &ActionRequest,
    ) -> ActionResult {
        if self.chrome.drawer || !self.accounts.open {
            return ActionResult::Unhandled;
        }
        let Some(key) = cx.a11y.action_part_key(request.node) else {
            return ActionResult::Unhandled;
        };
        let mut selected = None;
        self.accounts.controls(|id, _, _, control| {
            if key == id {
                selected = Some(control);
            }
        });
        let Some(control) = selected else {
            return ActionResult::Unhandled;
        };
        match request.action {
            Actions::FOCUS => cx.set_key_focus(self.area),
            Actions::PRESS => match control {
                Control::Back => self.account_back(cx),
                Control::Site(index) => self.edit_account_at(cx, index),
                Control::Add => self.account_page(cx, Some(Form::add())),
                Control::Favorites(action) => self.favorites_action(cx, action),
                Control::Help(action) => self.editor_action(cx, action),
                Control::Editor(action, _) => self.editor_action(cx, action),
                Control::Prompt(choice) => self.prompt_choose(cx, choice),
            },
            _ => return ActionResult::Unhandled,
        }
        self.area.redraw(cx);
        ActionResult::Handled
    }
}
