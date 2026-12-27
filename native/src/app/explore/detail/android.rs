use crate::app::android_runtime::vm;
use jni::{
    errors::{Error, Result as JavaResult},
    jni_sig, jni_str,
    objects::JObject,
};

pub(super) fn share_link(url: &str) -> Result<(), String> {
    vm()?
        .attach_current_thread_for_scope(|env| -> JavaResult<()> {
            let result = (|| {
                let raw: jni::sys::jobject = makepad_android_state::get_activity().cast();
                if raw.is_null() {
                    return Err(Error::WrongObjectType);
                }
                // Borrow the Activity reference for this call. Android owns the queued UI work.
                let activity = unsafe { env.as_cast_raw::<JObject>(&raw)? };
                let url = env.new_string(url)?;
                env.call_method(
                    &*activity,
                    jni_str!("shareExplorePost"),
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
