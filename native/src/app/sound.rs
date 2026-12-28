use jni::{
    errors::Result as JavaResult,
    jni_sig, jni_str,
    objects::{Global, JObject, JValue},
    Env, JavaVM,
};
use std::cell::Cell;

pub(super) struct Sound {
    vm: JavaVM,
    player: Global<JObject<'static>>,
    failed: Cell<bool>,
}

impl Sound {
    pub fn prepare(path: &str) -> Result<Self, String> {
        let vm = super::android_runtime::vm()?;
        let player = vm
            .attach_current_thread_for_scope(|env| -> JavaResult<_> {
                let player =
                    env.new_object(jni_str!("android/media/MediaPlayer"), jni_sig!("()V"), &[])?;
                let prepared = (|| {
                    let path = env.new_string(path)?;
                    env.call_method(
                        &player,
                        jni_str!("setDataSource"),
                        jni_sig!("(Ljava/lang/String;)V"),
                        &[JValue::from(&path)],
                    )?;
                    env.call_method(&player, jni_str!("prepare"), jni_sig!("()V"), &[])?;
                    env.new_global_ref(&player)
                })();
                if prepared.is_err() {
                    env.exception_clear();
                    env.call_method(&player, jni_str!("release"), jni_sig!("()V"), &[])?;
                }
                prepared
            })
            .map_err(|e| format!("Cannot prepare Android audio: {e}"))?;
        Ok(Self {
            vm,
            player,
            failed: Cell::new(false),
        })
    }

    fn call<T>(&self, work: impl FnOnce(&mut Env, &JObject) -> JavaResult<T>) -> Option<T> {
        if self.failed.get() {
            return None;
        }
        match self
            .vm
            .attach_current_thread_for_scope(|env| -> JavaResult<_> {
                let result = work(env, &self.player);
                if result.is_err() {
                    env.exception_clear();
                }
                result
            }) {
            Ok(value) => Some(value),
            Err(error) => {
                eprintln!("[developer] Android audio stopped: {error}");
                self.failed.set(true);
                self.release();
                None
            }
        }
    }

    fn release(&self) {
        if let Err(e) = self
            .vm
            .attach_current_thread_for_scope(|env| -> JavaResult<()> {
                env.call_method(&*self.player, jni_str!("release"), jni_sig!("()V"), &[])?;
                Ok(())
            })
        {
            eprintln!("[developer] Cannot release Android audio: {e}");
        }
    }

    pub fn position(&self) -> Option<u64> {
        self.call(|env, p| {
            if !env
                .call_method(p, jni_str!("isPlaying"), jni_sig!("()Z"), &[])?
                .z()?
            {
                return Ok(None);
            }
            Ok(Some(
                env.call_method(p, jni_str!("getCurrentPosition"), jni_sig!("()I"), &[])?
                    .i()?
                    .max(0) as u64,
            ))
        })
        .flatten()
    }
    pub fn play(&self, playing: bool) {
        self.call(|env, p| {
            let method = if playing {
                jni_str!("start")
            } else {
                jni_str!("pause")
            };
            env.call_method(p, method, jni_sig!("()V"), &[])?;
            Ok(())
        });
    }
    pub fn seek(&self, ms: u64) {
        self.call(|env, p| {
            const SEEK_CLOSEST: i32 = 3;
            env.call_method(
                p,
                jni_str!("seekTo"),
                jni_sig!("(JI)V"),
                &[JValue::Long(ms as i64), JValue::Int(SEEK_CLOSEST)],
            )?;
            Ok(())
        });
    }
    pub fn gain(&self, value: f64) {
        self.call(|env, p| {
            let gain = JValue::Float(value.clamp(0., 1.) as f32);
            env.call_method(p, jni_str!("setVolume"), jni_sig!("(FF)V"), &[gain, gain])?;
            Ok(())
        });
    }
    pub fn speed(&self, rate: f64) {
        self.call(|env, p| {
            let params = env
                .call_method(
                    p,
                    jni_str!("getPlaybackParams"),
                    jni_sig!("()Landroid/media/PlaybackParams;"),
                    &[],
                )?
                .l()?;
            env.call_method(
                &params,
                jni_str!("setSpeed"),
                jni_sig!("(F)Landroid/media/PlaybackParams;"),
                &[JValue::Float(rate as f32)],
            )?;
            env.call_method(
                p,
                jni_str!("setPlaybackParams"),
                jni_sig!("(Landroid/media/PlaybackParams;)V"),
                &[JValue::from(&params)],
            )?;
            Ok(())
        });
    }
}

impl Drop for Sound {
    fn drop(&mut self) {
        if !self.failed.get() {
            self.release()
        }
    }
}
