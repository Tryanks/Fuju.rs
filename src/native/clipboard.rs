// Linux selections can disappear when the last clipboard handle is dropped.
// Share one lazy handle across windows for the lifetime of the event loop.
#[derive(Default)]
pub(super) struct Clipboard {
    #[cfg(not(any(target_os = "ios", target_os = "android")))]
    handle: Option<arboard::Clipboard>,
}

#[cfg(not(any(target_os = "ios", target_os = "android")))]
impl Clipboard {
    fn open(&mut self) -> Option<&mut arboard::Clipboard> {
        if self.handle.is_none() {
            self.handle = arboard::Clipboard::new().ok();
        }
        self.handle.as_mut()
    }

    pub fn write(&mut self, text: String) -> bool {
        self.open().is_some_and(|c| c.set_text(text).is_ok())
    }

    pub fn read(&mut self) -> Option<String> {
        self.open()?.get_text().ok()
    }
}

#[cfg(target_os = "ios")]
mod ios {
    unsafe extern "C" {
        fn fj_ios_copy(bytes: *const u8, len: usize) -> bool;
        fn fj_ios_paste(len: *mut usize) -> *mut u8;
        fn free(memory: *mut std::ffi::c_void);
    }

    impl super::Clipboard {
        pub fn write(&mut self, text: String) -> bool {
            // The main-thread bridge copies the borrowed UTF-8 bytes.
            unsafe { fj_ios_copy(text.as_ptr(), text.len()) }
        }

        pub fn read(&mut self) -> Option<String> {
            let mut len = 0;
            let ptr = unsafe { fj_ios_paste(&mut len) };
            if ptr.is_null() {
                return None;
            }
            // The bridge returns a malloc allocation containing exactly len
            // UTF-8 bytes, including any embedded NULs.
            let bytes = unsafe { std::slice::from_raw_parts(ptr, len).to_vec() };
            unsafe { free(ptr.cast()) };
            String::from_utf8(bytes).ok()
        }
    }
}

#[cfg(target_os = "android")]
mod android {
    use jni::{
        JNIEnv, JavaVM,
        errors::Result,
        objects::{JObject, JString, JValue},
    };

    fn access<T>(op: impl FnOnce(&mut JNIEnv, &JObject) -> Result<T>) -> Option<T> {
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
        let result = env.with_local_frame(32, |env| -> Result<T> {
            let name = env.new_string("clipboard")?;
            let manager = env
                .call_method(
                    app,
                    "getSystemService",
                    "(Ljava/lang/String;)Ljava/lang/Object;",
                    &[JValue::Object(&name)],
                )?
                .l()?;
            op(env, &manager)
        });
        // A denied operation can throw. Clear only exceptions raised here,
        // so the next platform call on the native event thread can proceed.
        if env.exception_check().ok()? {
            let _ = env.exception_clear();
            return None;
        }
        result.ok()
    }

    fn primary(env: &mut JNIEnv, manager: &JObject) -> Result<Option<String>> {
        let clip = env
            .call_method(
                manager,
                "getPrimaryClip",
                "()Landroid/content/ClipData;",
                &[],
            )?
            .l()?;
        if clip.is_null() || env.call_method(&clip, "getItemCount", "()I", &[])?.i()? < 1 {
            return Ok(None);
        }
        let item = env
            .call_method(
                &clip,
                "getItemAt",
                "(I)Landroid/content/ClipData$Item;",
                &[JValue::Int(0)],
            )?
            .l()?;
        // A text paste must not implicitly load a URI from another app.
        let text = env
            .call_method(item, "getText", "()Ljava/lang/CharSequence;", &[])?
            .l()?;
        if text.is_null() {
            return Ok(None);
        }
        let string = JString::from(
            env.call_method(text, "toString", "()Ljava/lang/String;", &[])?
                .l()?,
        );
        Ok(Some(env.get_string(&string)?.into()))
    }

    impl super::Clipboard {
        pub fn write(&mut self, text: String) -> bool {
            access(|env, manager| {
                let value = env.new_string(&text)?;
                let clip = env.call_static_method(
                    "android/content/ClipData",
                    "newPlainText",
                    "(Ljava/lang/CharSequence;Ljava/lang/CharSequence;)Landroid/content/ClipData;",
                    &[JValue::Object(&JObject::null()), JValue::Object(&value)],
                )?.l()?;
                env.call_method(
                    manager,
                    "setPrimaryClip",
                    "(Landroid/content/ClipData;)V",
                    &[JValue::Object(&clip)],
                )?;
                // setPrimaryClip has no return value. A denied write or a
                // lost focus race must not silently delete a selection.
                Ok(primary(env, manager)?.as_ref() == Some(&text))
            })
            .unwrap_or(false)
        }

        pub fn read(&mut self) -> Option<String> {
            access(primary).flatten()
        }
    }
}
