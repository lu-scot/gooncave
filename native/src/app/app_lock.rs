#[cfg(target_os = "android")]
use super::*;
#[cfg(any(target_os = "android", test))]
mod accessibility;
#[cfg(test)]
mod tests;
#[cfg(target_os = "android")]
mod view;

const MIN_CODE: usize = 4;
const MAX_CODE: usize = 12;
const READ_ERROR: &str = "Could not read the lock settings.";
const CHANGE_ERROR: &str = "Could not change the app lock. Try again.";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Setting {
    Code,
    Biometric,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Options {
    pub(super) code: bool,
    pub(super) face: bool,
    pub(super) biometry: bool,
}

#[derive(serde::Deserialize)]
struct State {
    code: bool,
    face: bool,
    biometry: String,
    wait: u32,
    locked: bool,
}

impl State {
    fn options(&self) -> Options {
        Options {
            code: self.code,
            face: self.face,
            biometry: self.biometry == "biometric",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Change {
    DisableCode,
    EnableBiometry,
    DisableBiometry,
}

impl Change {
    fn action(self) -> &'static str {
        match self {
            Self::DisableCode => "clear",
            Self::EnableBiometry => "faceOn",
            Self::DisableBiometry => "faceOff",
        }
    }

    fn title(self) -> &'static str {
        match self {
            Self::DisableCode => "Turn off the code",
            Self::EnableBiometry => "Turn on Biometrics",
            Self::DisableBiometry => "Turn off Biometrics",
        }
    }
}

enum Sheet {
    Authenticate(Change),
    Choose,
    Confirm(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Input {
    Digit(char),
    Delete,
    Submit,
    Biometric,
    Cancel,
    Retry,
}

enum Job {
    State,
    Authenticate {
        code: Option<String>,
        change: Option<Change>,
    },
    EnableCode {
        code: String,
        confirm_face: bool,
    },
    EnableBiometry,
}

struct Answer {
    state: State,
    message: Option<&'static str>,
}

#[cfg(target_os = "android")]
async fn execute(job: Job) -> Result<Answer, String> {
    async fn authenticate(code: Option<&str>) -> Result<bool, String> {
        let action = if code.is_some() { "check" } else { "biometric" };
        android_runtime::lock(action, code)
            .await?
            .get("ok")
            .and_then(serde_json::Value::as_bool)
            .ok_or_else(|| "Android did not report an authentication result.".into())
    }

    let mut message = None;
    match job {
        Job::State => {}
        Job::Authenticate { code, change } => {
            if authenticate(code.as_deref()).await? {
                if let Some(change) = change {
                    if change != Change::EnableBiometry || authenticate(None).await? {
                        android_runtime::lock(change.action(), None).await?;
                    } else {
                        message = Some("Biometrics did not work, so it stays off.");
                    }
                }
            } else {
                message = Some(if code.is_some() {
                    "Wrong code."
                } else {
                    "Biometrics did not unlock. Try again."
                });
            }
        }
        Job::EnableCode { code, confirm_face } => {
            if !confirm_face || authenticate(None).await? {
                android_runtime::lock("set", Some(&code)).await?;
            } else {
                message = Some("Biometrics did not unlock.");
            }
        }
        Job::EnableBiometry => {
            if authenticate(None).await? {
                android_runtime::lock("faceOn", None).await?;
            } else {
                message = Some("Biometrics did not work, so it stays off.");
            }
        }
    }
    let state = serde_json::from_value(android_runtime::lock("state", None).await?)
        .map_err(|error| error.to_string())?;
    Ok(Answer { state, message })
}

type ResultMessage = (u64, Result<Answer, String>);

struct Bridge {
    requests: std::sync::mpsc::Sender<(u64, Job)>,
    results: std::sync::mpsc::Receiver<ResultMessage>,
}

#[cfg(target_os = "android")]
impl Bridge {
    fn start() -> Self {
        let (requests, jobs) = std::sync::mpsc::channel();
        let (responses, results) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build();
            for (id, job) in jobs {
                let result = match &runtime {
                    Ok(runtime) => runtime.block_on(execute(job)),
                    Err(error) => Err(error.to_string()),
                };
                if responses.send((id, result)).is_err() {
                    break;
                }
                makepad_platform::thread::SignalToUI::set_ui_signal();
            }
        });
        Self { requests, results }
    }
}

#[derive(Default)]
pub(super) struct Controller {
    bridge: Option<Bridge>,
    state: Option<State>,
    checking: bool,
    foreground: bool,
    serial: u64,
    busy: bool,
    sheet: Option<Sheet>,
    pin: String,
    message: Option<&'static str>,
    cooldown: Option<std::time::Instant>,
    #[cfg(target_os = "android")]
    timer: Option<Timer>,
    #[cfg(target_os = "android")]
    frame: Option<(NextFrame, bool)>,
    asked: bool,
    return_to_settings: bool,
    published: bool,
}

impl Controller {
    fn gate(&self) -> bool {
        self.checking || self.state.as_ref().is_none_or(|state| state.locked)
    }

    fn send(&mut self, job: Job, checking: bool) {
        self.serial = self.serial.wrapping_add(1);
        self.checking |= checking;
        self.busy = true;
        self.message = None;
        #[cfg(target_os = "android")]
        self.bridge.get_or_insert_with(Bridge::start);
        if self
            .bridge
            .as_ref()
            .is_none_or(|bridge| bridge.requests.send((self.serial, job)).is_err())
        {
            self.busy = false;
            self.checking = false;
            self.state = None;
            self.message = Some(READ_ERROR);
        }
    }

    fn seconds_left(&self) -> u64 {
        self.cooldown
            .and_then(|until| until.checked_duration_since(std::time::Instant::now()))
            .map_or(0, |time| {
                time.as_secs() + u64::from(time.subsec_nanos() > 0)
            })
    }

    fn collect(&mut self) -> bool {
        let Some((_, result)) = self.bridge.as_ref().and_then(|bridge| {
            bridge
                .results
                .try_iter()
                .filter(|(id, _)| *id == self.serial)
                .last()
        }) else {
            return false;
        };
        let was_checking = self.checking;
        self.checking = false;
        self.busy = false;
        match result {
            Ok(Answer { state, message }) => {
                if state.locked && self.state.as_ref().is_none_or(|old| !old.locked) {
                    self.asked = false;
                }
                if state.locked {
                    self.sheet = None;
                    self.pin.clear();
                } else if self.return_to_settings && message.is_none() && !was_checking {
                    self.sheet = None;
                }
                self.return_to_settings = false;
                self.cooldown = (state.wait > 0).then(|| {
                    std::time::Instant::now()
                        + std::time::Duration::from_secs(u64::from(state.wait))
                });
                self.message = message.filter(|_| state.wait == 0);
                self.state = Some(state);
            }
            Err(_) => {
                if was_checking {
                    self.state = None;
                    self.message = Some(READ_ERROR);
                } else {
                    self.message = Some(if self.gate() {
                        "Could not unlock GoonCave. Try again."
                    } else {
                        CHANGE_ERROR
                    });
                }
                self.return_to_settings = false;
            }
        }
        true
    }

    fn toggle(&mut self, setting: Setting) {
        let Some(state) = self
            .state
            .as_ref()
            .filter(|state| !state.locked && !self.busy)
        else {
            return;
        };
        self.pin.clear();
        self.message = None;
        self.sheet = match setting {
            Setting::Code if state.code => Some(Sheet::Authenticate(Change::DisableCode)),
            Setting::Code => Some(Sheet::Choose),
            Setting::Biometric if state.face => Some(Sheet::Authenticate(Change::DisableBiometry)),
            Setting::Biometric if state.code => Some(Sheet::Authenticate(Change::EnableBiometry)),
            Setting::Biometric => {
                self.send(Job::EnableBiometry, false);
                None
            }
        };
    }

    fn input(&mut self, action: Input) {
        if action == Input::Cancel && !self.gate() && !self.busy {
            self.sheet = None;
            self.pin.clear();
            self.message = None;
            return;
        }
        if self.busy {
            return;
        }
        if action == Input::Retry && self.state.is_none() {
            self.send(Job::State, true);
            return;
        }
        let Some(state) = &self.state else { return };
        match action {
            Input::Digit(digit) if self.pin.len() < MAX_CODE && self.seconds_left() == 0 => {
                self.pin.push(digit);
            }
            Input::Delete => {
                self.pin.pop();
            }
            Input::Submit if self.pin.len() >= MIN_CODE => match self.sheet.take() {
                Some(Sheet::Choose) => {
                    self.sheet = Some(Sheet::Confirm(std::mem::take(&mut self.pin)));
                    self.message = None;
                }
                Some(Sheet::Confirm(first)) => {
                    let code = std::mem::take(&mut self.pin);
                    if code != first {
                        self.sheet = Some(Sheet::Choose);
                        self.message = Some("The codes did not match. Choose a new one.");
                    } else {
                        self.sheet = Some(Sheet::Choose);
                        self.return_to_settings = true;
                        self.send(
                            Job::EnableCode {
                                code,
                                confirm_face: state.face,
                            },
                            false,
                        );
                    }
                }
                sheet => {
                    self.sheet = sheet;
                    if state.code && self.seconds_left() == 0 {
                        let code = std::mem::take(&mut self.pin);
                        self.verify(Some(code));
                    }
                }
            },
            Input::Biometric if state.face => {
                self.pin.clear();
                self.verify(None);
            }
            _ => {}
        }
    }

    fn verify(&mut self, code: Option<String>) {
        let change = match &self.sheet {
            Some(Sheet::Authenticate(change)) => Some(*change),
            _ => None,
        };
        self.return_to_settings = change.is_some();
        self.send(Job::Authenticate { code, change }, false);
    }

    fn view(&self) -> Option<LockView> {
        let gate = self.gate();
        let state = self.state.as_ref();
        let setting = self.sheet.as_ref().filter(|_| !gate);
        if !gate && setting.is_none() {
            return None;
        }
        let (title, submit, choosing) = match setting {
            Some(Sheet::Choose) => ("Choose a code", "Next", true),
            Some(Sheet::Confirm(_)) => ("Enter it again", "Turn on the code", true),
            Some(Sheet::Authenticate(change)) => (
                change.title(),
                if *change == Change::DisableCode {
                    "Turn off the code"
                } else {
                    "Continue"
                },
                false,
            ),
            None if self.checking => ("Opening your library", "Unlock", false),
            None => ("GoonCave is locked", "Unlock", false),
        };
        let keypad = !self.checking && (choosing || state.is_some_and(|state| state.code));
        let biometric = !self.checking && !choosing && state.is_some_and(|state| state.face);
        let wait = if choosing { 0 } else { self.seconds_left() };
        let fallback = if keypad {
            match setting {
                Some(Sheet::Choose) => "4 to 12 digits.",
                Some(Sheet::Confirm(_)) => "The same code, to be sure.",
                _ => "Enter your code.",
            }
        } else {
            ""
        };
        let (message, error) = if wait > 0 {
            (
                format!(
                    "Too many wrong codes. Try again in {} min.",
                    wait.div_ceil(60)
                ),
                true,
            )
        } else if let Some(message) = self.message {
            (message.to_owned(), true)
        } else {
            (fallback.to_owned(), false)
        };
        Some(LockView {
            title,
            submit,
            message,
            error,
            keypad,
            biometric,
            cancel: setting.is_some(),
            retry: state.is_none() && !self.busy,
            busy: self.busy,
            waiting_for_pin: wait > 0,
            can_submit: self.pin.len() >= MIN_CODE && !self.busy && wait == 0,
            dots: self.pin.len(),
        })
    }

    #[cfg(target_os = "android")]
    fn event(&mut self, cx: &mut Cx, event: &Event) -> bool {
        let mut changed = !self.published;
        if matches!(event, Event::Pause) {
            self.foreground = false;
            self.frame = None;
            if let Some(timer) = self.timer.take() {
                cx.stop_timer(timer);
            }
        }
        if matches!(event, Event::Startup | Event::Resume) {
            self.foreground = true;
            self.send(Job::State, true);
            changed = true;
        }
        if matches!(event, Event::Signal) {
            changed |= self.collect();
        }
        if let Event::Actions(actions) = event {
            for action in actions {
                if let Some(input) = action.downcast_ref::<Input>() {
                    self.input(*input);
                    changed = true;
                } else if let Some(setting) = action.downcast_ref::<Setting>() {
                    self.toggle(*setting);
                    changed = true;
                }
            }
        }
        if self
            .timer
            .is_some_and(|timer| timer.is_event(event).is_some())
        {
            self.timer = None;
            changed = true;
        }
        if self.foreground
            && self.timer.is_none()
            && self.seconds_left() > 0
            && self.view().is_some()
        {
            self.timer = Some(cx.start_timeout(1.));
        }
        if let Some((frame, drawn)) = self.frame {
            if frame.is_event(event).is_some() {
                if !drawn {
                    self.frame = Some((cx.new_next_frame(), true));
                } else {
                    self.frame = None;
                    if self.foreground {
                        if let Err(error) = android_runtime::reveal_lock_cover(self.gate()) {
                            gooncave_core::eprintln!(
                                "[developer] Could not reveal the protected app window: {error}"
                            );
                        }
                        if self.gate()
                            && !self.checking
                            && !self.asked
                            && !self.busy
                            && self
                                .state
                                .as_ref()
                                .is_some_and(|state| state.face && state.biometry == "biometric")
                        {
                            self.asked = true;
                            self.input(Input::Biometric);
                            return true;
                        }
                    }
                }
            }
        }
        self.published = true;
        changed
    }
}

#[derive(Clone)]
pub(super) struct LockView {
    title: &'static str,
    submit: &'static str,
    message: String,
    error: bool,
    keypad: bool,
    biometric: bool,
    cancel: bool,
    retry: bool,
    busy: bool,
    waiting_for_pin: bool,
    can_submit: bool,
    dots: usize,
}

#[cfg(target_os = "android")]
impl App {
    pub(super) fn android_lock_event(&mut self, cx: &mut Cx, event: &Event) -> bool {
        let was_gated = self.android_lock.gate();
        if self.android_lock.event(cx, event) {
            let view = self.android_lock.view();
            let view_is_open = view.is_none();
            self.ui
                .widget(cx, ids!(app_controls))
                .set_visible(cx, view_is_open);
            let widget = self.ui.widget(cx, ids!(gallery));
            if let Some(mut gallery) = widget.borrow_mut::<Gallery>() {
                if !view_is_open && gallery.android_lock_view.is_none() {
                    gallery.android_lock_targets.clear();
                    gallery.android_lock_focus = None;
                    cx.hide_text_ime();
                }
                gallery.android_lock_options = self.android_lock.state.as_ref().map(State::options);
                gallery.android_lock_view = view;
                if gallery.android_lock_view.is_none() {
                    if let Some(message) = self.android_lock.message.take() {
                        gallery
                            .notices
                            .push_back(imports::Notice::Error(message.into()));
                    }
                }
                gallery.area.redraw(cx);
            }
            if self.android_lock.foreground {
                self.android_lock.frame = Some((cx.new_next_frame(), false));
            }
            if was_gated && view_is_open && self.android_lock.foreground && self.playing.is_some() {
                reconcile_video_playback(cx, &self.ui.video_player(cx, ids!(player)), false);
            }
            self.ui.redraw(cx);
        }
        self.android_lock.gate() || self.android_lock.sheet.is_some()
    }
}
