use gtk::{gio, gio::prelude::*, glib};
use makepad_widgets::makepad_platform::thread::SignalToUI;
use makepad_widgets::tween::{set_tween_ticker, tween_ticker_ref};
use makepad_widgets::Cx;
use std::sync::{
    atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering},
    OnceLock,
};

const PORTAL: &str = "org.freedesktop.portal.Desktop";
const PATH: &str = "/org/freedesktop/portal/desktop";
const SETTINGS: &str = "org.freedesktop.portal.Settings";
const APPEARANCE: &str = "org.freedesktop.appearance";
const SCHEME: &str = "color-scheme";
const GNOME_INTERFACE: &str = "org.gnome.desktop.interface";
const TEXT_SCALE: &str = "text-scaling-factor";
const ENABLE_ANIMATIONS: &str = "enable-animations";
const REDUCE_MOTION_KEY_NAME: &str = "reduced-motion";
static DARK: AtomicU8 = AtomicU8::new(0);
static ANIMATIONS_OFF: AtomicBool = AtomicBool::new(false);
static REDUCE_MOTION_KEY: AtomicBool = AtomicBool::new(false);
static SCALE: AtomicU64 = AtomicU64::new(1.0_f64.to_bits());

pub(super) fn scale() -> f64 {
    f64::from_bits(SCALE.load(Ordering::Acquire))
}

fn set_scale(value: &glib::Variant) {
    let scale = portal_scale(value);
    if SCALE.swap(scale.to_bits(), Ordering::AcqRel) != scale.to_bits() {
        SignalToUI::set_ui_signal();
    }
}

fn portal_scale(value: &glib::Variant) -> f64 {
    let scale = if value.is_type(glib::VariantTy::VARIANT) {
        value.as_variant().and_then(|scale| scale.get::<f64>())
    } else {
        value.get::<f64>()
    };
    scale
        .filter(|scale| scale.is_finite() && *scale > 0.)
        .unwrap_or(1.)
}

pub(crate) fn dark() -> Option<bool> {
    match DARK.load(Ordering::Acquire) {
        1 => Some(false),
        2 => Some(true),
        _ => None,
    }
}

fn set_dark(dark: bool) {
    let value = if dark { 2 } else { 1 };
    if DARK.swap(value, Ordering::AcqRel) != value {
        SignalToUI::set_ui_signal();
    }
}

fn portal_dark(value: &glib::Variant) -> bool {
    // Older portals return Read values inside an additional variant.
    let value = if value.is_type(glib::VariantTy::VARIANT) {
        value.as_variant().and_then(|v| v.get::<u32>())
    } else {
        value.get::<u32>()
    };
    value == Some(1)
}

/// Reduced when the portal's `enable-animations` is false or its `reduced-motion` is 1.
pub(crate) fn reduced_motion() -> bool {
    ANIMATIONS_OFF.load(Ordering::Acquire) || REDUCE_MOTION_KEY.load(Ordering::Acquire)
}

fn set_flag(flag: &AtomicBool, value: bool) {
    if flag.swap(value, Ordering::AcqRel) != value {
        SignalToUI::set_ui_signal();
    }
}

/// Copies the system setting into the app-wide tween ticker, which every
/// animation reads through `reduced_motion`.
pub(crate) fn sync_reduced_motion(cx: &mut Cx) {
    let reduced = reduced_motion();
    if tween_ticker_ref(cx).reduced_motion != reduced {
        set_tween_ticker(cx, |ticker| ticker.reduced_motion = reduced);
    }
}

/// Accepts a plain value or the same value inside the extra variant that Read returns.
fn unwrap_variant(value: &glib::Variant) -> Option<glib::Variant> {
    if value.is_type(glib::VariantTy::VARIANT) {
        value.as_variant()
    } else {
        Some(value.clone())
    }
}

fn portal_bool(value: &glib::Variant) -> Option<bool> {
    unwrap_variant(value)?.get::<bool>()
}

fn portal_u32(value: &glib::Variant) -> Option<u32> {
    unwrap_variant(value)?.get::<u32>()
}

pub(super) fn wayland_only() -> bool {
    static WAYLAND: OnceLock<bool> = OnceLock::new();
    *WAYLAND.get_or_init(|| {
        ["WAYLAND_DISPLAY", "WAYLAND_SOCKET"]
            .into_iter()
            .any(|key| std::env::var_os(key).is_some_and(|value| !value.is_empty()))
            && !std::env::var_os("DISPLAY").is_some_and(|value| !value.is_empty())
    })
}

/// Called on the GLib context that owns the network watcher.
pub(super) fn watch() -> Option<Box<dyn FnOnce()>> {
    let mut stops: Vec<Box<dyn FnOnce()>> = Vec::new();
    let (mut scheme_answered, mut motion_answered) = (false, false);
    if let Ok(bus) = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE) {
        let (subscription, scheme, motion) = watch_portal(&bus);
        scheme_answered = scheme;
        motion_answered = motion;
        stops.push(Box::new(move || bus.signal_unsubscribe(subscription)));
    }
    // GSettings is read only when the portal did not answer for that setting.
    if !scheme_answered {
        stops.extend(watch_gsettings_scheme());
    }
    if !motion_answered {
        stops.extend(watch_gsettings_animations());
    }
    Some(Box::new(move || {
        for stop in stops {
            stop();
        }
    }))
}

/// Subscribes first, so a change while the app runs is seen even when a read fails.
/// Returns the subscription and whether the portal answered for the colour scheme and for motion.
fn watch_portal(bus: &gio::DBusConnection) -> (gio::SignalSubscriptionId, bool, bool) {
    // X11 already includes text scaling in Xft.dpi.
    let wayland_only = wayland_only();
    let subscription = bus.signal_subscribe(
        Some(PORTAL),
        Some(SETTINGS),
        Some("SettingChanged"),
        Some(PATH),
        None,
        gio::DBusSignalFlags::NONE,
        move |_, _, _, _, _, args| {
            if let Some((namespace, key, value)) = args.get::<(String, String, glib::Variant)>() {
                apply_setting(wayland_only, &namespace, &key, &value);
            }
        },
    );
    let read = |namespace: &str, key: &str| {
        let params = (namespace, key).to_variant();
        bus.call_sync(
            Some(PORTAL),
            PATH,
            SETTINGS,
            "Read",
            Some(&params),
            None,
            gio::DBusCallFlags::NONE,
            1500,
            gio::Cancellable::NONE,
        )
        .ok()?
        .get::<(glib::Variant,)>()
        .map(|(value,)| value)
    };
    if wayland_only {
        if let Some(value) = read(GNOME_INTERFACE, TEXT_SCALE) {
            set_scale(&value);
        }
    }
    let scheme = read(APPEARANCE, SCHEME);
    if let Some(value) = &scheme {
        set_dark(portal_dark(value));
    }
    let animations = read(GNOME_INTERFACE, ENABLE_ANIMATIONS);
    let reduce = read(APPEARANCE, REDUCE_MOTION_KEY_NAME);
    if let Some(value) = &animations {
        set_flag(&ANIMATIONS_OFF, portal_bool(value) == Some(false));
    }
    if let Some(value) = &reduce {
        set_flag(&REDUCE_MOTION_KEY, portal_u32(value) == Some(1));
    }
    (
        subscription,
        scheme.is_some(),
        animations.is_some() || reduce.is_some(),
    )
}

fn apply_setting(wayland_only: bool, namespace: &str, key: &str, value: &glib::Variant) {
    match (namespace, key) {
        (APPEARANCE, SCHEME) => set_dark(portal_dark(value)),
        (GNOME_INTERFACE, ENABLE_ANIMATIONS) => {
            set_flag(&ANIMATIONS_OFF, portal_bool(value) == Some(false));
        }
        (APPEARANCE, REDUCE_MOTION_KEY_NAME) => {
            set_flag(&REDUCE_MOTION_KEY, portal_u32(value) == Some(1));
        }
        (GNOME_INTERFACE, TEXT_SCALE) if wayland_only => set_scale(value),
        _ => {}
    }
}

/// Used only when the portal does not answer: a standalone GNOME session may have GSettings
/// without the settings portal.
fn watch_gsettings_animations() -> Option<Box<dyn FnOnce()>> {
    let schema = gio::SettingsSchemaSource::default()?.lookup(GNOME_INTERFACE, true)?;
    if !schema.has_key(ENABLE_ANIMATIONS) {
        return None;
    }
    let settings = gio::Settings::new_full(&schema, None::<&gio::SettingsBackend>, None);
    set_flag(&ANIMATIONS_OFF, !settings.boolean(ENABLE_ANIMATIONS));
    let change = settings.connect_changed(Some(ENABLE_ANIMATIONS), |settings, _| {
        set_flag(&ANIMATIONS_OFF, !settings.boolean(ENABLE_ANIMATIONS));
    });
    Some(Box::new(move || settings.disconnect(change)))
}

fn watch_gsettings_scheme() -> Option<Box<dyn FnOnce()>> {
    let schema = gio::SettingsSchemaSource::default()?.lookup(GNOME_INTERFACE, true)?;
    if !schema.has_key(SCHEME) {
        return None;
    }
    let settings = gio::Settings::new_full(&schema, None::<&gio::SettingsBackend>, None);
    let update = |settings: &gio::Settings| {
        set_dark(settings.string(SCHEME).as_str() == "prefer-dark");
    };
    let change = settings.connect_changed(Some(SCHEME), move |settings, _| update(settings));
    update(&settings);
    Some(Box::new(move || settings.disconnect(change)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn portal_scheme_accepts_both_read_and_signal_variants() {
        for value in [0u32, 1, 2, 99] {
            let raw = value.to_variant();
            assert_eq!(portal_dark(&raw), value == 1);
            assert_eq!(portal_dark(&raw.to_variant()), value == 1);
        }
        assert!(!portal_dark(&"invalid".to_variant()));
    }

    #[test]
    fn portal_motion_keys_parse_read_and_signal_forms() {
        assert_eq!(portal_bool(&false.to_variant()), Some(false));
        assert_eq!(portal_bool(&false.to_variant().to_variant()), Some(false));
        assert_eq!(portal_bool(&true.to_variant()), Some(true));
        assert_eq!(portal_bool(&"no".to_variant()), None);
        assert_eq!(portal_u32(&1u32.to_variant()), Some(1));
        assert_eq!(portal_u32(&1u32.to_variant().to_variant()), Some(1));
        assert_eq!(portal_u32(&true.to_variant()), None);
    }

    #[test]
    fn reduced_motion_is_either_portal_key_and_reaches_the_ticker() {
        let mut cx = Cx::new(Box::new(|_, _| {}));
        for (animations_off, reduce_key, expected) in [
            (false, false, false),
            (true, false, true),
            (false, true, true),
            (true, true, true),
            (false, false, false),
        ] {
            set_flag(&ANIMATIONS_OFF, animations_off);
            set_flag(&REDUCE_MOTION_KEY, reduce_key);
            sync_reduced_motion(&mut cx);
            assert_eq!(reduced_motion(), expected);
            assert_eq!(tween_ticker_ref(&cx).reduced_motion, expected);
        }
    }

    #[test]
    fn portal_scale_accepts_fractional_settings_and_rejects_bad_values() {
        let scale = 1.25_f64.to_variant();
        assert_eq!(portal_scale(&scale), 1.25);
        assert_eq!(portal_scale(&scale.to_variant()), 1.25);
        for value in [f64::NAN, f64::INFINITY, 0., -1.] {
            assert_eq!(portal_scale(&value.to_variant()), 1.);
        }
    }
}
