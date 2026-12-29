use super::*;
use form::Field;

#[derive(Default)]
pub(in crate::app) struct Fields {
    active: bool,
    rects: [Option<Rect>; 6],
    engine: Option<Rect>,
    locked: bool,
}

pub(in crate::app) fn place(cx: &mut Cx, view: ViewRef, r: Option<Rect>) {
    view.set_visible(cx, r.is_some());
    if let Some(r) = r {
        view.set_walk(
            cx,
            Walk {
                abs_pos: Some(r.pos),
                width: Size::Fixed(r.size.x),
                height: Size::Fixed(r.size.y),
                ..Default::default()
            },
        );
    }
}

impl App {
    fn account_inputs(&self, cx: &mut Cx) -> [(Field, ViewRef, TextInputRef); 6] {
        [
            (
                Field::Address,
                self.ui.view(cx, ids!(account_address_bar)),
                self.ui.text_input(cx, ids!(account_address)),
            ),
            (
                Field::Username,
                self.ui.view(cx, ids!(account_user_bar)),
                self.ui.text_input(cx, ids!(account_user)),
            ),
            (
                Field::ApiKey,
                self.ui.view(cx, ids!(account_api_bar)),
                self.ui.text_input(cx, ids!(account_api)),
            ),
            (
                Field::SessionCookie,
                self.ui.view(cx, ids!(account_session_bar)),
                self.ui.text_input(cx, ids!(account_session)),
            ),
            (
                Field::CookieA,
                self.ui.view(cx, ids!(account_a_bar)),
                self.ui.text_input(cx, ids!(account_a)),
            ),
            (
                Field::CookieB,
                self.ui.view(cx, ids!(account_b_bar)),
                self.ui.text_input(cx, ids!(account_b)),
            ),
        ]
    }
    pub(in crate::app) fn account_key(&self, cx: &mut Cx, e: &KeyEvent, g: &mut Gallery) -> bool {
        if e.key_code != KeyCode::Tab || g.accounts.prompt.is_some() {
            return false;
        }
        let fields = self.account_inputs(cx);
        let visible: Vec<_> = fields
            .iter()
            .enumerate()
            .filter(|(i, _)| self.account_fields.rects[*i].is_some())
            .collect();
        if visible.is_empty() {
            return false;
        }
        let index = visible
            .iter()
            .position(|(_, (_, _, field))| field.borrow().is_some_and(|input| input.key_focus(cx)));
        let next = if e.modifiers.shift {
            (index.unwrap_or(0) + visible.len() - 1) % visible.len()
        } else {
            index.map_or(0, |i| (i + 1) % visible.len())
        };
        visible[next].1 .2.set_key_focus(cx);
        true
    }
    pub(in crate::app) fn account_events(
        &mut self,
        cx: &mut Cx,
        event: &Event,
        g: &mut Gallery,
    ) -> bool {
        if !g.accounts.open && !self.account_fields.active {
            return false;
        }
        let colors = g.palette();
        let state = &mut g.accounts;
        if self.account_fields.active != state.open {
            self.account_fields.active = state.open;
            self.ui
                .widget(cx, ids!(bottom_bar))
                .set_visible(cx, !state.open && !g.settings.open);
            self.ui.widget(cx, ids!(toolbar)).set_visible(cx, false);
            self.input_rect = None;
            cx.set_key_focus(g.area);
        }
        let sync = std::mem::take(&mut state.sync);
        let show = state.open && state.prompt.is_none();
        let mut submit = false;
        let mut changed = false;
        for (i, (field, bar, mut input)) in self.account_inputs(cx).into_iter().enumerate() {
            let rect = state.editor.field(field).filter(|_| show);
            if rect.is_some() && (sync || self.account_fields.rects[i].is_none()) {
                if let Some(form) = &state.form {
                    let label = form.label(field);
                    script_apply_eval!(cx, input, {a11y_name: #(label)});
                }
            }
            if sync || !state.open {
                let value = state.form.as_ref().map_or("", |form| form.text(field));
                input.set_text(cx, value);
                if field.secret() {
                    input.set_empty_text(
                        cx,
                        if state.form.as_ref().is_some_and(|form| form.saved(field)) {
                            "••••••••".into()
                        } else {
                            String::new()
                        },
                    );
                }
            }
            if self.account_fields.rects[i] != rect {
                if rect.is_some() && self.account_fields.rects[i].is_none() {
                    style_field(cx, input.clone(), colors);
                }
                place(cx, bar, rect);
                self.account_fields.rects[i] = rect;
            }
            if state.busy != self.account_fields.locked {
                input.set_is_read_only(cx, state.busy);
            }
            if !sync && !state.busy && rect.is_some() {
                if let (Event::Actions(actions), Some(form)) = (event, &mut state.form) {
                    if input.changed(actions).is_some() {
                        let edited = form.set_text(field, input.text());
                        changed |= edited && field == Field::Address;
                        state.error = None;
                        g.area.redraw(cx);
                    }
                    submit |= input.returned(actions).is_some();
                }
            }
        }
        self.account_fields.locked = state.busy;
        let rect = state.editor.engine().filter(|_| show);
        let dropdown = self.ui.drop_down(cx, ids!(account_engine));
        if rect != self.account_fields.engine {
            place(cx, self.ui.view(cx, ids!(account_engine_bar)), rect);
            if rect.is_some() && self.account_fields.engine.is_none() {
                if let Some(catalog) = &state.catalog {
                    style_dropdown(cx, dropdown.clone(), colors);
                    dropdown.set_labels(
                        cx,
                        std::iter::once("Choose engine".to_owned())
                            .chain(
                                catalog
                                    .engines
                                    .iter()
                                    .map(|engine| form::engine_label(&engine.engine).to_owned()),
                            )
                            .collect(),
                    );
                    let selected = state
                        .form
                        .as_ref()
                        .and_then(|form| form.engine())
                        .and_then(|kind| {
                            catalog
                                .engines
                                .iter()
                                .position(|engine| engine.engine == kind)
                        })
                        .map_or(0, |index| index + 1);
                    dropdown.set_selected_item(cx, selected);
                }
            }
            self.account_fields.engine = rect;
        }
        if rect.is_some() && !state.busy {
            if let (Event::Actions(a), Some(form), Some(catalog)) =
                (event, &mut state.form, &state.catalog)
            {
                if let Some(i) = dropdown.changed(a) {
                    let engine = i
                        .checked_sub(1)
                        .and_then(|i| catalog.engines.get(i))
                        .map_or("", |e| e.engine.as_str());
                    form.choose_engine(catalog, engine);
                    g.area.redraw(cx);
                }
            }
        }
        if changed {
            g.account_address_changed(cx);
        }
        if submit {
            g.submit_account(cx);
        }
        true
    }
}
