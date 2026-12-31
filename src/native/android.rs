use jni::{JNIEnv, JavaVM, errors::Result, objects::JObject};

pub(super) fn with_context<T>(op: impl FnOnce(&mut JNIEnv, &JObject) -> Result<T>) -> Option<T> {
    // android-activity registers a process-wide Application global ref
    // before launching the native event loop. Borrow that reference and
    // keep all other JNI objects in this operation's local frame.
    let context = ndk_context::android_context();
    let vm = unsafe { JavaVM::from_raw(context.vm().cast()) }.ok()?;
    let mut env = vm.attach_current_thread().ok()?;
    if env.exception_check().ok()? {
        return None;
    }
    let global = context.context() as jni::sys::jobject;
    // JObject is transparent over jobject. A borrowed reference avoids
    // taking ownership of the global as a local reference.
    let app = unsafe { &*std::ptr::from_ref(&global).cast::<JObject<'static>>() };
    let result = env.with_local_frame(32, |env| -> Result<T> { op(env, app) });
    // A denied operation can throw. Clear only exceptions raised here,
    // so the next platform call on the native event thread can proceed.
    if env.exception_check().ok()? {
        let _ = env.exception_clear();
        return None;
    }
    result.ok()
}
