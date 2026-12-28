use super::*;

#[cfg(test)]
pub(super) use gooncave_core::flatpak_update::{app_commit, step, Step};

pub(super) fn portal() -> Option<gooncave_core::flatpak_update::Portal> {
    gooncave_core::flatpak_update::Portal::for_app("app.gooncave.desktop", || {
        send(&json!({"restart": true}));
    })
}
