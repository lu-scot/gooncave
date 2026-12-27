use super::{Catalog, DetectedEngine, Detection, Preset, Removal, Site, UnknownEngine};
use serde_json::{json, Map, Value};
use url::Url;

pub const DETECT_DELAY_MS: u64 = 600;
pub const DETECT_TIMEOUT_MS: u64 = 8_000;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Field {
    Address,
    Username,
    ApiKey,
    SessionCookie,
    CookieA,
    CookieB,
}

impl Field {
    pub fn secret(self) -> bool {
        matches!(
            self,
            Self::ApiKey | Self::SessionCookie | Self::CookieA | Self::CookieB
        )
    }
}

pub enum Mode {
    Add,
    Preset(Preset),
    Edit(Site),
}

pub enum DetectionState {
    Idle,
    Pending,
    Found(DetectedEngine),
    Unknown(UnknownEngine),
    Error(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DetectRequest {
    pub revision: u64,
    pub base_url: String,
}

pub enum Action {
    Create(Value),
    Update {
        id: String,
        patch: Value,
        check: bool,
    },
    Remove {
        id: String,
        delete_downloaded: bool,
    },
}

pub struct Form {
    pub mode: Mode,
    pub detection: DetectionState,
    sign_in_available: bool,
    revision: u64,
    picked_engine: Option<String>,
    address: String,
    username: String,
    api_key: String,
    session_cookie: String,
    cookie_a: String,
    cookie_b: String,
}

impl Form {
    fn new(mode: Mode, username: String, sign_in_available: bool) -> Self {
        Self {
            mode,
            detection: DetectionState::Idle,
            sign_in_available,
            revision: 0,
            picked_engine: None,
            address: String::new(),
            username,
            api_key: String::new(),
            session_cookie: String::new(),
            cookie_a: String::new(),
            cookie_b: String::new(),
        }
    }

    pub fn add() -> Self {
        Self::new(Mode::Add, String::new(), false)
    }

    pub fn preset(preset: &Preset) -> Self {
        Self::new(Mode::Preset(preset.clone()), String::new(), false)
    }

    pub fn edit(site: &Site, sign_in_available: bool) -> Self {
        Self::new(
            Mode::Edit(site.clone()),
            site.username.clone().unwrap_or_default(),
            sign_in_available,
        )
    }

    pub fn fields(&self) -> Vec<Field> {
        use Field::*;
        let site = match &self.mode {
            Mode::Add => return vec![Address],
            Mode::Preset(_) => return Vec::new(),
            Mode::Edit(site) => site,
        };
        if self.sign_in_available && site.engine == "furaffinity" {
            return Vec::new();
        }
        let mut fields = Vec::new();
        let schema = site.engine_credential_schema.as_str();
        if matches!(
            schema,
            "username+apikey" | "userid+apikey" | "username+session-cookie"
        ) {
            fields.push(Username);
        }
        if matches!(
            schema,
            "username+apikey" | "userid+apikey" | "apikey-only" | "token"
        ) {
            fields.push(ApiKey);
        }
        if site.engine == "furaffinity" {
            fields.extend([CookieA, CookieB]);
        } else if site.engine_supports_session_cookie && !self.sign_in_available {
            fields.push(SessionCookie);
        }
        fields
    }

    pub fn label(&self, field: Field) -> &'static str {
        let schema = match &self.mode {
            Mode::Edit(site) => site.engine_credential_schema.as_str(),
            _ => "",
        };
        match field {
            Field::Address => "Any booru address",
            Field::Username if schema == "userid+apikey" => "User ID",
            Field::Username => "Username",
            Field::ApiKey if schema == "token" => "Token",
            Field::ApiKey => "API key",
            Field::SessionCookie => "Session cookie",
            Field::CookieA => "Cookie a",
            Field::CookieB => "Cookie b",
        }
    }

    pub fn text(&self, field: Field) -> &str {
        match field {
            Field::Address => &self.address,
            Field::Username => &self.username,
            Field::ApiKey => &self.api_key,
            Field::SessionCookie => &self.session_cookie,
            Field::CookieA => &self.cookie_a,
            Field::CookieB => &self.cookie_b,
        }
    }

    /// True if the field changed. For the address, true means its normalized address changed.
    pub fn set_text(&mut self, field: Field, value: String) -> bool {
        if !self.fields().contains(&field) || self.text(field) == value {
            return false;
        }
        match field {
            Field::Address => {
                let changed = https(&self.address) != https(&value);
                self.address = value;
                if changed {
                    self.revision = self.revision.wrapping_add(1);
                    self.picked_engine = None;
                    self.detection = DetectionState::Idle;
                }
                return changed;
            }
            Field::Username => self.username = value,
            Field::ApiKey => self.api_key = value,
            Field::SessionCookie => self.session_cookie = value,
            Field::CookieA => self.cookie_a = value,
            Field::CookieB => self.cookie_b = value,
        }
        true
    }

    pub fn engine(&self) -> Option<&str> {
        match &self.mode {
            Mode::Preset(site) => Some(&site.engine),
            Mode::Edit(site) => Some(&site.engine),
            Mode::Add => match &self.detection {
                DetectionState::Found(site) => Some(&site.engine),
                DetectionState::Unknown(_) => self.picked_engine.as_deref(),
                _ => None,
            },
        }
    }

    pub fn choose_engine(&mut self, catalog: &Catalog, engine: &str) -> bool {
        if !matches!(self.mode, Mode::Add) || !matches!(self.detection, DetectionState::Unknown(_))
        {
            return false;
        }
        self.picked_engine = if engine.is_empty() {
            None
        } else if catalog.engines.iter().any(|e| e.engine == engine) {
            Some(engine.to_owned())
        } else {
            return false;
        };
        true
    }

    pub fn detect_request(&mut self) -> Option<DetectRequest> {
        if !matches!(self.mode, Mode::Add)
            || !matches!(
                self.detection,
                DetectionState::Idle | DetectionState::Error(_)
            )
        {
            return None;
        }
        let base_url = https(&self.address);
        if base_url.is_empty() {
            return None;
        }
        if let Err(message) = address(&base_url) {
            self.detection = DetectionState::Error(message.into());
            return None;
        }
        self.revision = self.revision.wrapping_add(1);
        self.detection = DetectionState::Pending;
        Some(DetectRequest {
            revision: self.revision,
            base_url,
        })
    }

    pub fn apply_detection(
        &mut self,
        request: &DetectRequest,
        result: Result<Detection, String>,
    ) -> bool {
        if !matches!(self.mode, Mode::Add)
            || !matches!(self.detection, DetectionState::Pending)
            || request.revision != self.revision
            || request.base_url != https(&self.address)
        {
            return false;
        }
        self.detection = match result {
            Ok(Detection::Found(site)) => DetectionState::Found(site),
            Ok(Detection::Unknown(site)) => DetectionState::Unknown(site),
            Err(error) => DetectionState::Error(error),
        };
        true
    }

    pub fn sign_in_available(&self) -> bool {
        self.sign_in_available
    }

    pub fn submit(&self) -> Result<Action, String> {
        match &self.mode {
            Mode::Preset(site) => Ok(Action::Create(
                json!({"name":preset_name(site),"engine":site.engine,"baseUrl":site.base_url,"enabled":true}),
            )),
            Mode::Add => {
                let base_url = https(&self.address);
                let parsed = address(&base_url)?;
                let name = host(&parsed).ok_or("Enter a complete HTTP or HTTPS site address.")?;
                let engine = self.engine().ok_or("Choose or detect the site's engine.")?;
                Ok(Action::Create(
                    json!({"name":name,"engine":engine,"baseUrl":base_url,"enabled":true}),
                ))
            }
            Mode::Edit(site) => {
                let fields = self.fields();
                if fields.is_empty() {
                    return Err("This site has no credential fields to save.".into());
                }
                let mut patch = Map::new();
                if fields.contains(&Field::Username) {
                    let name = self.username.trim();
                    patch.insert(
                        "username".into(),
                        if name.is_empty() {
                            Value::Null
                        } else {
                            json!(name)
                        },
                    );
                }
                if fields.contains(&Field::ApiKey) && !self.api_key.trim().is_empty() {
                    patch.insert("apiKey".into(), json!(self.api_key.trim()));
                }
                if fields.contains(&Field::CookieA) {
                    let a = self.cookie_a.trim();
                    let b = self.cookie_b.trim();
                    if a.is_empty() != b.is_empty() {
                        return Err("Cookie a and Cookie b must be entered together".into());
                    }
                    if !a.is_empty() {
                        patch.insert("sessionCookie".into(), json!(format!("a={a}; b={b}")));
                    }
                } else if fields.contains(&Field::SessionCookie)
                    && !self.session_cookie.trim().is_empty()
                {
                    patch.insert("sessionCookie".into(), json!(self.session_cookie.trim()));
                }
                Ok(Action::Update {
                    id: site.id.clone(),
                    patch: Value::Object(patch),
                    check: true,
                })
            }
        }
    }

    pub fn saved(&self, field: Field) -> bool {
        let Mode::Edit(site) = &self.mode else {
            return false;
        };
        match field {
            Field::ApiKey => site.has_api_key,
            Field::SessionCookie | Field::CookieA | Field::CookieB => site.has_session_cookie,
            _ => false,
        }
    }

    pub fn clear(&self, field: Field) -> Option<Action> {
        let Mode::Edit(site) = &self.mode else {
            return None;
        };
        if !self.fields().contains(&field) || !self.saved(field) {
            return None;
        }
        let key = if field == Field::ApiKey {
            "apiKey"
        } else {
            "sessionCookie"
        };
        Some(Action::Update {
            id: site.id.clone(),
            patch: json!({ (key): Value::Null }),
            check: false,
        })
    }
}

fn https(value: &str) -> String {
    let value = value.trim();
    if value.is_empty() || value.contains("://") {
        value.to_owned()
    } else {
        format!("https://{value}")
    }
}

fn address(base: &str) -> Result<Url, &'static str> {
    let url = Url::parse(base).map_err(|_| "Enter a complete HTTP or HTTPS site address.")?;
    if !matches!(url.scheme(), "http" | "https")
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.fragment().is_some()
    {
        return Err("Use an HTTP or HTTPS address without a password or fragment.");
    }
    if url.query().is_some() {
        return Err("Enter the site's base address without query parameters.");
    }
    Ok(url)
}

fn host(url: &Url) -> Option<String> {
    let name = url.host_str()?;
    Some(match url.port() {
        Some(port) => format!("{name}:{port}"),
        None => name.to_owned(),
    })
}

pub fn preset_name(preset: &Preset) -> &str {
    if preset.key == "RULE34" {
        "rule34.xxx"
    } else {
        &preset.name
    }
}

pub fn engine_label(engine: &str) -> &str {
    match engine {
        "danbooru" => "Danbooru",
        "moebooru" => "Moebooru (yande.re / konachan)",
        "gelbooru" => "Gelbooru",
        "sankaku" => "Sankaku",
        "philomena" => "Philomena (Derpibooru)",
        "shimmie" => "Shimmie2",
        "szurubooru" => "Szurubooru",
        "furaffinity" => "FurAffinity",
        _ => engine,
    }
}

pub fn presets<'a>(catalog: &'a Catalog, sites: &[Site]) -> Vec<&'a Preset> {
    ["E621", "E926", "DANBOORU", "RULE34", "FURAFFINITY"]
        .into_iter()
        .filter_map(|key| catalog.presets.iter().find(|preset| preset.key == key))
        .filter(|preset| {
            let preset_host = Url::parse(&preset.base_url).ok().and_then(|u| host(&u));
            !sites.iter().any(|site| {
                site.preset_key.as_deref() == Some(preset.key.as_str())
                    || (preset_host.is_some()
                        && preset_host == Url::parse(&site.base_url).ok().and_then(|u| host(&u)))
            })
        })
        .collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RemovalChoice {
    Keep,
    Delete,
}

pub struct RemovalPrompt {
    id: String,
    downloaded: usize,
    pub title: String,
    pub message: String,
}

impl RemovalPrompt {
    pub fn new(site: &Site, counts: &Removal) -> Self {
        let name = &site.name;
        let mut message =
            format!("{name} is removed from this device and the devices that sync with it.");
        if counts.online_only > 0 {
            let posts = if counts.online_only == 1 {
                "post"
            } else {
                "posts"
            };
            message.push_str(&format!(
                " {} {posts} of {name} that this device only shows from sync will leave the library.",
                counts.online_only
            ));
        }
        if counts.downloaded > 0 {
            let posts = if counts.downloaded == 1 {
                "post is"
            } else {
                "posts are"
            };
            message.push_str(&format!(
                " {} {posts} also downloaded on this device. Other devices keep the files they downloaded.",
                counts.downloaded
            ));
        }
        Self {
            id: site.id.clone(),
            downloaded: counts.downloaded,
            title: format!("Remove {name}?"),
            message,
        }
    }

    pub fn choices(&self) -> &[RemovalChoice] {
        if self.downloaded == 0 {
            &[RemovalChoice::Keep]
        } else {
            &[RemovalChoice::Keep, RemovalChoice::Delete]
        }
    }

    pub fn label(&self, choice: RemovalChoice) -> &'static str {
        match choice {
            RemovalChoice::Keep if self.downloaded == 0 => "Remove site",
            RemovalChoice::Keep => "Remove site, keep downloaded files",
            RemovalChoice::Delete => "Remove site and delete downloaded files",
        }
    }

    pub fn choose(&self, choice: RemovalChoice) -> Option<Action> {
        self.choices().contains(&choice).then(|| Action::Remove {
            id: self.id.clone(),
            delete_downloaded: choice == RemovalChoice::Delete,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gooncave_core::db::Database;

    #[test]
    fn detect_replies_and_manual_engines_belong_to_one_address() {
        let catalog = super::super::catalog().unwrap();
        let mut form = Form::add();
        assert!(form.set_text(Field::Address, "First.example.invalid".into()));
        let first = form.detect_request().unwrap();
        assert!(form.detect_request().is_none());

        form.set_text(Field::Address, "Other.example.invalid:8443".into());
        let next = form.detect_request().unwrap();
        assert!(!form.apply_detection(&first, Err("Old response".into())));
        assert!(form.apply_detection(
            &next,
            Ok(Detection::Unknown(UnknownEngine {
                message: "Choose an engine".into(),
                tried: vec![],
                attempts: vec![],
            }))
        ));
        assert!(!form.choose_engine(&catalog, "not-an-engine"));
        assert!(form.choose_engine(&catalog, "danbooru"));
        let Action::Create(config) = form.submit().unwrap() else {
            panic!("Expected a site draft");
        };
        assert_eq!(config["name"], "other.example.invalid:8443");
        assert_eq!(config["baseUrl"], "https://Other.example.invalid:8443");
        assert_eq!(config["engine"], "danbooru");

        form.set_text(Field::Address, "First.example.invalid".into());
        let third = form.detect_request().unwrap();
        assert!(!form.apply_detection(&first, Err("Old response for same address".into())));
        assert!(form.apply_detection(&third, Err("Try again".into())));
        assert!(form.engine().is_none());
        assert!(form.submit().is_err());
    }

    #[tokio::test]
    async fn fields_preserve_secrets_until_an_explicit_clear_and_validate_cookie_pairs() {
        let root = tempfile::tempdir().unwrap();
        let db = Database::open(&root.path().join("data"), &root.path().join("library")).unwrap();
        let site = super::super::create(
            &db,
            json!({
                "name":"Test account","engine":"furaffinity","baseUrl":"https://example.invalid",
                "username":"fixture","sessionCookie":"a=previous-a; b=previous-b"
            }),
        )
        .await
        .unwrap();
        let mut form = Form::edit(&site, false);
        assert_eq!(
            form.fields(),
            vec![Field::Username, Field::CookieA, Field::CookieB]
        );
        assert_eq!(form.text(Field::CookieA), "");
        assert!(form.saved(Field::CookieA));
        let Action::Update {
            patch, check: true, ..
        } = form.submit().unwrap()
        else {
            panic!("Expected save and check");
        };
        assert_eq!(patch, json!({"username":"fixture"}));
        form.set_text(Field::CookieA, "new-a".into());
        assert!(form.submit().is_err());
        form.set_text(Field::CookieB, " new-b ".into());
        let Action::Update { patch, .. } = form.submit().unwrap() else {
            panic!("Expected replacement");
        };
        assert_eq!(patch["sessionCookie"], "a=new-a; b=new-b");
        let Some(Action::Update {
            patch,
            check: false,
            ..
        }) = form.clear(Field::CookieB)
        else {
            panic!("Expected explicit clear");
        };
        assert_eq!(patch, json!({"sessionCookie":null}));
        assert!(Form::edit(&site, true).fields().is_empty());
        assert!(Form::edit(&site, true).clear(Field::CookieA).is_none());
    }
    #[tokio::test]
    async fn offered_presets_and_removal_choices_match_the_current_local_sites() {
        let catalog = super::super::catalog().unwrap();
        let initial = presets(&catalog, &[]);
        assert_eq!(
            initial.iter().map(|p| p.key.as_str()).collect::<Vec<_>>(),
            ["E621", "E926", "DANBOORU", "RULE34", "FURAFFINITY"]
        );
        let rule34 = initial[3];
        let Action::Create(config) = Form::preset(rule34).submit().unwrap() else {
            panic!("Expected a preset draft");
        };
        assert_eq!(config["name"], "rule34.xxx");
        let root = tempfile::tempdir().unwrap();
        let db = Database::open(&root.path().join("data"), &root.path().join("library")).unwrap();
        let site = super::super::create(&db, config).await.unwrap();
        assert!(!presets(&catalog, std::slice::from_ref(&site))
            .iter()
            .any(|entry| entry.key == "RULE34"));

        let only_online = RemovalPrompt::new(
            &site,
            &Removal {
                online_only: 1,
                downloaded: 0,
            },
        );
        assert_eq!(only_online.label(RemovalChoice::Keep), "Remove site");
        assert!(only_online.choose(RemovalChoice::Delete).is_none());
        let downloaded = RemovalPrompt::new(
            &site,
            &Removal {
                online_only: 0,
                downloaded: 2,
            },
        );
        assert!(downloaded.message.contains("2 posts are also downloaded"));
        let Some(Action::Remove {
            id,
            delete_downloaded: true,
        }) = downloaded.choose(RemovalChoice::Delete)
        else {
            panic!("Expected explicit deletion");
        };
        assert_eq!(id, site.id);
    }
}
