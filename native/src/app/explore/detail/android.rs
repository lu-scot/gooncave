use crate::app::android_runtime::vm;
use jni::{
    errors::{Error, Result as JavaResult},
    jni_sig, jni_str,
    objects::JObject,
};

pub(in crate::app) fn share_link(url: &str) -> Result<(), String> {
    share(jni_str!("shareExplorePost"), url)
}

pub(in crate::app) fn share_original(path: &str) -> Result<(), String> {
    share(jni_str!("shareOriginal"), path)
}

fn share(method: &'static jni::strings::JNIStr, value: &str) -> Result<(), String> {
    vm()?
        .attach_current_thread_for_scope(|env| -> JavaResult<()> {
            let result = (|| {
                let raw: jni::sys::jobject = makepad_android_state::get_activity().cast();
                if raw.is_null() {
                    return Err(Error::WrongObjectType);
                }
                // Borrow the Activity reference for this call. Android owns the queued UI work.
                let activity = unsafe { env.as_cast_raw::<JObject>(&raw)? };
                let url = env.new_string(value)?;
                env.call_method(
                    &*activity,
                    method,
                    jni_sig!("(Ljava/lang/String;)V"),
                    &[(&url).into()],
                )?;
                Ok(())
            })();
            if result.is_err() {
                env.exception_clear();
            }
            result
        })
        .map_err(|error| error.to_string())
}
