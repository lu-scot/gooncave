use super::Input;
use makepad_widgets::makepad_platform::a11y_tree::{Node, Role};

/// Makepad reuses the widget's node from the previous draw, so the unlocked draw must clear
/// the lock title it wrote last time.
pub(super) fn title_node(view: Option<(&str, &str)>, node: &mut Node) {
    match view {
        Some((title, message)) => {
            node.role = Role::Heading;
            node.name = title.into();
            node.description = message.into();
        }
        None => {
            node.role = Role::default();
            node.name.clear();
            node.description.clear();
        }
    }
}

fn key(input: Input) -> u64 {
    match input {
        Input::Digit(digit @ '0'..='9') => u64::from(digit as u32 - '0' as u32) + 1,
        Input::Digit(_) => 0,
        Input::Delete => 11,
        Input::Submit => 12,
        Input::Biometric => 13,
        Input::Cancel => 14,
        Input::Retry => 15,
    }
}

fn label(input: Input, submit: &str) -> String {
    match input {
        Input::Digit(digit) => digit.to_string(),
        Input::Delete => "Delete digit".into(),
        Input::Submit => submit.into(),
        Input::Biometric => "Unlock with Biometrics".into(),
        Input::Cancel => "Cancel".into(),
        Input::Retry => "Try again".into(),
    }
}

fn digit_count(dots: usize) -> String {
    format!(
        "{dots} of {} to {} digits entered",
        super::MIN_CODE,
        super::MAX_CODE
    )
}

#[cfg(target_os = "android")]
mod gallery {
    use super::{digit_count, key, label, title_node};
    use crate::app::Gallery;
    use makepad_widgets::{
        makepad_platform::{a11y, a11y_tree},
        *,
    };

    impl Gallery {
        pub(in crate::app) fn android_lock_semantics(&self, node: &mut a11y_tree::Node) {
            title_node(
                self.android_lock_view
                    .as_ref()
                    .map(|view| (view.title, view.message.as_str())),
                node,
            );
        }

        pub(in crate::app) fn android_lock_semantics_parts(
            &self,
            out: &mut Vec<(u64, Option<u64>, a11y_tree::Node)>,
        ) {
            let Some(view) = &self.android_lock_view else {
                return;
            };
            if let Some(bounds) = self.android_lock_pin_bounds {
                out.push((
                    16,
                    None,
                    a11y_tree::Node {
                        role: a11y_tree::Role::Status,
                        name: digit_count(view.dots),
                        bounds: a11y::semantic_rect(bounds),
                        live: a11y_tree::Live::Polite,
                        ..Default::default()
                    },
                ));
            }
            for (bounds, input) in &self.android_lock_targets {
                let key = key(*input);
                if key == 0 {
                    continue;
                }
                out.push((
                    key,
                    None,
                    a11y_tree::Node {
                        role: a11y_tree::Role::Button,
                        name: label(*input, view.submit),
                        bounds: a11y::semantic_rect(*bounds),
                        actions: a11y_tree::Actions::PRESS | a11y_tree::Actions::FOCUS,
                        states: a11y_tree::States::FOCUSABLE,
                        ..Default::default()
                    },
                ));
            }
        }

        pub(in crate::app) fn android_lock_accessibility_action(
            &mut self,
            cx: &mut Cx,
            request: &a11y_tree::ActionRequest,
        ) -> a11y_tree::ActionResult {
            use a11y_tree::{ActionResult, Actions};
            if self.android_lock_view.is_none() {
                return ActionResult::Unhandled;
            }
            let Some(key) = cx.a11y.action_part_key(request.node) else {
                return ActionResult::Unhandled;
            };
            let Some(input) = self
                .android_lock_targets
                .iter()
                .find_map(|(_, input)| (key != 0 && super::key(*input) == key).then_some(*input))
            else {
                return ActionResult::Unsupported;
            };
            if request.action == Actions::PRESS {
                cx.action(input);
            } else if request.action == Actions::FOCUS {
                self.android_lock_focus = Some(input);
                self.area.redraw(cx);
            } else {
                return ActionResult::Unhandled;
            }
            ActionResult::Handled
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unlocked_draw_clears_the_title_the_lock_left_on_the_reused_node() {
        let mut node = Node::default();
        title_node(Some(("Opening your library", "Unlock")), &mut node);
        assert_eq!(node.role, Role::Heading);
        title_node(None, &mut node);
        assert_eq!(node.role, Role::default());
        assert!(node.name.is_empty() && node.description.is_empty(), "{node:?}");
    }


    #[test]
    fn keypad_nodes_have_distinct_stable_keys_and_action_names() {
        let inputs = (0..=9).map(|d| Input::Digit(char::from(b'0' + d))).chain([
            Input::Delete,
            Input::Submit,
            Input::Biometric,
            Input::Cancel,
            Input::Retry,
        ]);
        let keys: std::collections::BTreeSet<_> = inputs.clone().map(key).collect();
        assert_eq!(keys.len(), 15);
        assert!(!keys.contains(&0));
        assert_eq!(key(Input::Digit('x')), 0);
        assert_eq!(label(Input::Digit('4'), "Unlock"), "4");
        assert_eq!(label(Input::Submit, "Turn on the code"), "Turn on the code");
        assert_eq!(label(Input::Delete, "Unlock"), "Delete digit");
        assert_eq!(label(Input::Biometric, "Unlock"), "Unlock with Biometrics");
        assert_eq!(digit_count(3), "3 of 4 to 12 digits entered");
    }
}
