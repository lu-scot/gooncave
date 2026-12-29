use serde::Serialize;
use serde_json::Value;
use std::{fs, io, path::Path};

pub(crate) const SETTINGS_FILE: &str = "appearance.json";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Mode {
    Light,
    Dark,
    #[default]
    System,
}

impl Mode {
    pub(crate) const ALL: [Self; 3] = [Self::Light, Self::Dark, Self::System];

    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Light => "Light",
            Self::Dark => "Dark",
            Self::System => "System",
        }
    }

    fn from_saved(value: Option<&str>) -> Self {
        match value {
            Some("light") => Self::Light,
            Some("dark") => Self::Dark,
            _ => Self::System,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Accent(usize);

impl Default for Accent {
    fn default() -> Self {
        ACCENTS[0]
    }
}

impl Accent {
    pub(crate) fn id(self) -> &'static str {
        ACCENT_DATA[self.0].id
    }

    pub(crate) fn label(self) -> &'static str {
        ACCENT_DATA[self.0].label
    }

    pub(crate) fn swatch(self) -> u32 {
        ACCENT_DATA[self.0].swatch
    }

    pub(crate) fn from_id(id: &str) -> Option<Self> {
        ACCENTS.into_iter().find(|accent| accent.id() == id)
    }
}

pub(crate) const ACCENTS: [Accent; ACCENT_DATA.len()] = {
    let mut accents = [Accent(0); ACCENT_DATA.len()];
    let mut index = 0;
    while index < accents.len() {
        accents[index] = Accent(index);
        index += 1;
    }
    accents
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Appearance {
    pub mode: Mode,
    pub accent: Accent,
    pub(crate) quick: [Option<Quick>; PAGES.len()],
    pub(crate) hidden: [bool; SECTIONS.len()],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Palette {
    pub dark: bool,
    pub page: u32,
    pub background: u32,
    pub foreground: u32,
    pub foreground_soft: u32,
    pub card: u32,
    pub popover: u32,
    pub section: u32,
    pub button: u32,
    pub button_hover: u32,
    pub muted: u32,
    pub muted_foreground: u32,
    pub outline: u32,
    pub input: u32,
    pub destructive: u32,
    pub warning: u32,
    pub warning_foreground: u32,
    pub success: u32,
    pub surface_media: u32,
    pub primary: u32,
    pub primary_foreground: u32,
    pub ring: u32,
    pub accent_link: u32,
}

impl Palette {
    pub(crate) fn tile_control(self) -> u32 {
        (self.muted & 0xffffff00) | 0x9e
    }
}

impl Appearance {
    pub(crate) fn action(self, page: Page) -> Quick {
        self.quick[page as usize].unwrap_or_else(|| page.initial())
    }

    pub(crate) fn choose(&mut self, page: Page, action: Quick) {
        if page.choices().contains(&action) {
            self.quick[page as usize] = (action != page.initial()).then_some(action);
        }
    }

    pub(crate) fn shows(self, section: Section) -> bool {
        !self.hidden[section as usize]
    }

    pub(crate) fn toggle(&mut self, section: Section) {
        self.hidden[section as usize] ^= true;
    }

    pub(crate) fn is_dark(self, system_dark: bool) -> bool {
        match self.mode {
            Mode::Light => false,
            Mode::Dark => true,
            Mode::System => system_dark,
        }
    }

    pub(crate) fn palette(self, system_dark: bool) -> Palette {
        let dark = self.is_dark(system_dark);
        let accent = &ACCENT_DATA[self.accent.0];
        let (base, roles) = if dark {
            (DARK, accent.dark)
        } else {
            (LIGHT, accent.light)
        };
        Palette {
            primary: roles[0],
            primary_foreground: roles[1],
            ring: roles[2],
            accent_link: roles[3],
            ..base
        }
    }

    /// Missing settings use the defaults. An obsolete choice only affects its own field.
    pub(crate) fn load(data_dir: &Path) -> io::Result<Self> {
        let bytes = match fs::read(data_dir.join(SETTINGS_FILE)) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(error) => return Err(error),
        };
        let saved: Value = serde_json::from_slice(&bytes)?;
        Ok(Self {
            quick: PAGES.map(|page| {
                let action: Quick =
                    serde_json::from_value(saved.get("quickActions")?.get(page.key())?.clone())
                        .ok()?;
                (page.choices().contains(&action) && action != page.initial()).then_some(action)
            }),
            hidden: SECTIONS.map(|(_, id, _)| {
                saved
                    .get("hiddenSections")
                    .and_then(Value::as_array)
                    .is_some_and(|sections| sections.iter().any(|item| item == id))
            }),
            mode: Mode::from_saved(saved.get("mode").and_then(Value::as_str)),
            accent: saved
                .get("accent")
                .and_then(Value::as_str)
                .and_then(Accent::from_id)
                .unwrap_or_default(),
        })
    }

    /// The file is local to this installation and outside the synchronized settings database.
    pub(crate) fn save(self, data_dir: &Path) -> io::Result<()> {
        fs::create_dir_all(data_dir)?;
        let mut file = tempfile::NamedTempFile::new_in(data_dir)?;
        let mut saved = serde_json::json!({"mode": self.mode, "accent": self.accent.id()});
        let hidden: Vec<_> = SECTIONS
            .iter()
            .filter_map(|&(section, id, _)| (!self.shows(section)).then_some(id))
            .collect();
        if self.quick.iter().any(Option::is_some) {
            for page in PAGES {
                saved["quickActions"][page.key()] = serde_json::json!(self.action(page));
            }
        }
        if !hidden.is_empty() {
            saved["hiddenSections"] = serde_json::json!(hidden);
        }
        serde_json::to_writer(&mut file, &saved)?;
        file.as_file().sync_all()?;
        file.persist(data_dir.join(SETTINGS_FILE))?;
        Ok(())
    }
}

pub(crate) fn system_dark(_cx: &makepad_widgets::Cx) -> bool {
    #[cfg(target_os = "linux")]
    if let Some(dark) = crate::app::system_appearance::dark() {
        return dark;
    }
    #[cfg(target_os = "android")]
    if let makepad_widgets::makepad_platform::OsType::Android(params) = _cx.os_type() {
        return params.night_mode;
    }
    makepad_widgets::makepad_draw::makepad_platform::host_dark().unwrap_or(true)
}

struct AccentData {
    id: &'static str,
    label: &'static str,
    swatch: u32,
    dark: [u32; 4],
    light: [u32; 4],
}

// BEGIN GENERATED APPEARANCE
// Generated by native/scripts/generate-appearance.mjs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Page {
    Gallery,
    Explore,
    File,
    Post,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Quick {
    Add,
    Sync,
    None,
    Unread,
    Subscribe,
    Share,
    Vote,
    Delete,
    Keep,
    Favorite,
}

pub(crate) const PAGES: [Page; 4] = [Page::Gallery, Page::Explore, Page::File, Page::Post];
impl Page {
    fn key(self) -> &'static str {
        match self {
            Self::Gallery => "gallery",
            Self::Explore => "explore",
            Self::File => "file",
            Self::Post => "post",
        }
    }

    pub(crate) fn choices(self) -> &'static [Quick] {
        use Quick::*;
        match self {
            Self::Gallery => &[Add, Sync, None],
            Self::Explore => &[Unread, Subscribe, None],
            Self::File => &[Share, Vote, Delete, Keep, None],
            Self::Post => &[Favorite, Vote, Share, None],
        }
    }

    fn initial(self) -> Quick {
        match self {
            Self::Gallery => Quick::Add,
            Self::Explore => Quick::Unread,
            Self::File => Quick::Share,
            Self::Post => Quick::Favorite,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Section {
    Pools,
    Related,
    Description,
    Tags,
    Comments,
    Info,
}

pub(crate) const SECTIONS: [(Section, &str, &str); 6] = [
    (Section::Pools, "pools", "Pools"),
    (Section::Related, "related", "Related posts"),
    (Section::Description, "description", "Description"),
    (Section::Tags, "tags", "Tags"),
    (Section::Comments, "comments", "Comments"),
    (Section::Info, "info", "File info"),
];

const ACCENT_DATA: [AccentData; 13] = [
    AccentData {
        id: "tint-2",
        label: "Pastel orange (1 of 13)",
        swatch: 0xf8bc64ff,
        dark: [0xffc87cff, 0x634000ff, 0xffc87cff, 0xffc87cff],
        light: [0x835600ff, 0xfff8f2ff, 0x835600ff, 0x835600ff],
    },
    AccentData {
        id: "tint-3",
        label: "Pastel yellow (2 of 13)",
        swatch: 0xd8c865ff,
        dark: [0xfff4c2ff, 0x675c0eff, 0xfff4c2ff, 0xfff4c2ff],
        light: [0x6c5f00ff, 0xfff9e7ff, 0x6c5f00ff, 0x6c5f00ff],
    },
    AccentData {
        id: "tint-4",
        label: "Pastel lime (3 of 13)",
        swatch: 0xb2d17fff,
        dark: [0xf1ffd3ff, 0x4f6629ff, 0xf1ffd3ff, 0xf1ffd3ff],
        light: [0x49680eff, 0xf0ffd0ff, 0x49680eff, 0x49680eff],
    },
    AccentData {
        id: "tint-5",
        label: "Pastel green (4 of 13)",
        swatch: 0x8ed6a3ff,
        dark: [0xe9ffebff, 0x2f6a45ff, 0xe9ffebff, 0xe9ffebff],
        light: [0x006e3cff, 0xe8ffeaff, 0x006e3cff, 0x006e3cff],
    },
    AccentData {
        id: "tint-6",
        label: "Pastel teal (5 of 13)",
        swatch: 0x76d7c6ff,
        dark: [0xe5fff8ff, 0x016b5fff, 0xe5fff8ff, 0xe5fff8ff],
        light: [0x006b5fff, 0xe3fff7ff, 0x006b5fff, 0x006b5fff],
    },
    AccentData {
        id: "tint-7",
        label: "Pastel cyan (6 of 13)",
        swatch: 0x75d4e5ff,
        dark: [0xd1f8ffff, 0x00646fff, 0xd1f8ffff, 0xd1f8ffff],
        light: [0x006975ff, 0xecfcffff, 0x006975ff, 0x006975ff],
    },
    AccentData {
        id: "tint-8",
        label: "Pastel blue (7 of 13)",
        swatch: 0x89cefcff,
        dark: [0xbae2ffff, 0x015476ff, 0xbae2ffff, 0xbae2ffff],
        light: [0x00668eff, 0xf5f9ffff, 0x00668eff, 0x00668eff],
    },
    AccentData {
        id: "blue",
        label: "Blue",
        swatch: 0x8bb5f8ff,
        dark: [0xa7c8ffff, 0x1c4170ff, 0xa7c8ffff, 0xa7c8ffff],
        light: [0x255fa7ff, 0xf8f8ffff, 0x255fa7ff, 0x255fa7ff],
    },
    AccentData {
        id: "tint-9",
        label: "Pastel blue (9 of 13)",
        swatch: 0xadc7ffff,
        dark: [0xb1c9ffff, 0x254172ff, 0xb1c9ffff, 0xb1c9ffff],
        light: [0x305ea8ff, 0xf9f8ffff, 0x305ea8ff, 0x305ea8ff],
    },
    AccentData {
        id: "tint-10",
        label: "Pastel violet (10 of 13)",
        swatch: 0xc9bfffff,
        dark: [0xcec5ffff, 0x443c74ff, 0xcec5ffff, 0xcec5ffff],
        light: [0x5f53a7ff, 0xfcf7ffff, 0x5f53a7ff, 0x5f53a7ff],
    },
    AccentData {
        id: "tint-11",
        label: "Pastel purple (11 of 13)",
        swatch: 0xe7b4f9ff,
        dark: [0xf5d1ffff, 0x654073ff, 0xf5d1ffff, 0xf5d1ffff],
        light: [0x7f4995ff, 0xfff7fcff, 0x7f4995ff, 0x7f4995ff],
    },
    AccentData {
        id: "tint-0",
        label: "Pastel red (12 of 13)",
        swatch: 0xffb3b0ff,
        dark: [0xffb7b4ff, 0x6d2e2eff, 0xffb7b4ff, 0xffb7b4ff],
        light: [0x9d4242ff, 0xfff7f6ff, 0x9d4242ff, 0x9d4242ff],
    },
    AccentData {
        id: "tint-1",
        label: "Pastel orange (13 of 13)",
        swatch: 0xffb68fff,
        dark: [0xffb288ff, 0x652f0cff, 0xffb288ff, 0xffb288ff],
        light: [0x984912ff, 0xfff7f5ff, 0x984912ff, 0x984912ff],
    },
];

const DARK: Palette = Palette {
    dark: true,
    page: 0x000000ff,
    background: 0x1f1f1fff,
    foreground: 0xffffffff,
    foreground_soft: 0xf7f7f7ff,
    card: 0x1a1a1aff,
    popover: 0x242424ff,
    section: 0x1a1a1aff,
    button: 0x2e2e2eff,
    button_hover: 0x383838ff,
    muted: 0x2e2e2eff,
    muted_foreground: 0xa6a6a6ff,
    outline: 0xffffff1f,
    input: 0x808080ff,
    destructive: 0xdc2828ff,
    warning: 0xf4b42aff,
    warning_foreground: 0x1f180fff,
    success: 0x2ecc70ff,
    surface_media: 0x0a0a0aff,
    primary: 0,
    primary_foreground: 0,
    ring: 0,
    accent_link: 0,
};

const LIGHT: Palette = Palette {
    dark: false,
    page: 0xf5f5f5ff,
    background: 0xffffffff,
    foreground: 0x121212ff,
    foreground_soft: 0x121212ff,
    card: 0xffffffff,
    popover: 0xffffffff,
    section: 0xffffffff,
    button: 0xe8e8e8ff,
    button_hover: 0xdbdbdbff,
    muted: 0xe8e8e8ff,
    muted_foreground: 0x616161ff,
    outline: 0x00000024,
    input: 0x7a7a7aff,
    destructive: 0xdc2828ff,
    warning: 0xc27400ff,
    warning_foreground: 0xffffffff,
    success: 0x1e8549ff,
    surface_media: 0xe6e6e6ff,
    primary: 0,
    primary_foreground: 0,
    ring: 0,
    accent_link: 0,
};

pub(crate) fn tag_colors(category: &str) -> (u32, u32, u32) {
    match category {
        "artist" => (0xedd198ff, 0x342300ff, 0x704f00ff),
        "character" => (0xafe4b9ff, 0x003011ff, 0x09672eff),
        "copyright" => (0xf3c2eeff, 0x3b1539ff, 0x793974ff),
        "species" => (0xffc5acff, 0x441600ff, 0x893a0eff),
        "lore" => (0xcddda1ff, 0x222b00ff, 0x4e5d00ff),
        "invalid" => (0xffc3c1ff, 0x461115ff, 0x8c3439ff),
        "meta" => (0xcfd5dbff, 0x23272bff, 0x4f565eff),
        _ => (0xb2d9ffff, 0x00274aff, 0x0e5794ff),
    }
}
// END GENERATED APPEARANCE

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system_follows_host_but_explicit_modes_override_it() {
        let mut settings = Appearance::default();
        assert_eq!(settings.palette(true).page, 0x000000ff);
        assert_eq!(settings.palette(false).page, 0xf5f5f5ff);
        settings.mode = Mode::Light;
        assert_eq!(settings.palette(true).page, settings.palette(false).page);
        settings.mode = Mode::Dark;
        assert_eq!(settings.palette(false).page, settings.palette(true).page);
        assert_eq!(Mode::ALL.map(Mode::label), ["Light", "Dark", "System"]);
    }

    #[test]
    fn selecting_an_accent_changes_roles_without_tinting_neutral_surfaces() {
        let orange = Appearance::default();
        assert_eq!(orange.accent.id(), "tint-2");
        assert_eq!(orange.accent.swatch(), 0xf8bc64ff);
        assert_eq!(orange.palette(true).primary, 0xffc87cff);
        assert_eq!(orange.palette(false).primary, 0x835600ff);

        let blue = Appearance {
            accent: Accent::from_id("blue").unwrap(),
            ..orange
        };
        assert_eq!(blue.accent.label(), "Blue");
        assert_eq!(blue.accent.swatch(), 0x8bb5f8ff);
        for dark in [false, true] {
            let tinted = blue.palette(dark);
            let default = orange.palette(dark);
            assert_ne!(tinted.primary, default.primary);
            assert_eq!(tinted.ring, tinted.primary);
            assert_eq!(tinted.accent_link, tinted.primary);
            assert_eq!(tinted.section, default.section);
            assert_eq!(tinted.button, default.button);
        }
        assert_eq!(ACCENTS.len(), 13);
    }

    #[test]
    fn saves_device_choices_and_recovers_known_fields_from_older_settings() {
        let directory = tempfile::tempdir().unwrap();
        let data = directory.path().join("device");
        assert_eq!(Appearance::load(&data).unwrap(), Appearance::default());
        let chosen = Appearance {
            mode: Mode::Light,
            accent: Accent::from_id("blue").unwrap(),
            ..Default::default()
        };
        chosen.save(&data).unwrap();
        assert_eq!(Appearance::load(&data).unwrap(), chosen);
        let path = data.join(SETTINGS_FILE);
        fs::write(
            &path,
            br#"{"mode":"dark","accent":"removed","style":"old"}"#,
        )
        .unwrap();
        let recovered = Appearance::load(&data).unwrap();
        assert_eq!(recovered.mode, Mode::Dark);
        assert_eq!(recovered.accent, Accent::default());
        fs::write(&path, b"not-json").unwrap();
        assert_eq!(
            Appearance::load(&data).unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
    }

    #[test]
    fn hidden_sections_preserve_order_and_ignore_obsolete_values() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(SETTINGS_FILE);
        fs::write(
            &path,
            br#"{"hiddenSections":["info",false,"pools","old","info"]}"#,
        )
        .unwrap();
        let mut prefs = Appearance::load(dir.path()).unwrap();
        assert!(!prefs.shows(Section::Pools));
        assert!(prefs.shows(Section::Description));
        prefs.toggle(Section::Tags);
        prefs.save(dir.path()).unwrap();
        let saved: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(
            saved["hiddenSections"],
            serde_json::json!(["pools", "tags", "info"])
        );
        assert_eq!(Appearance::load(dir.path()).unwrap(), prefs);
        for (section, _, _) in SECTIONS {
            if !prefs.shows(section) {
                prefs.toggle(section);
            }
        }
        assert_eq!(prefs, Appearance::default());
    }

    #[test]
    fn quick_actions_reject_cross_page_choices_without_losing_valid_siblings() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(SETTINGS_FILE);
        fs::write(&path, br#"{"quickActions":{"gallery":"delete","explore":"subscribe","file":"vote","post":false}}"#).unwrap();
        let mut prefs = Appearance::load(dir.path()).unwrap();
        assert_eq!(
            PAGES.map(|page| prefs.action(page)),
            [Quick::Add, Quick::Subscribe, Quick::Vote, Quick::Favorite]
        );
        prefs.choose(Page::Post, Quick::Delete);
        assert_eq!(prefs.action(Page::Post), Quick::Favorite);
        for page in PAGES {
            for &choice in page.choices() {
                prefs.choose(page, choice);
                prefs.save(dir.path()).unwrap();
                assert_eq!(Appearance::load(dir.path()).unwrap().action(page), choice);
            }
        }
        assert_eq!(Appearance::load(dir.path()).unwrap(), prefs);
    }
}
