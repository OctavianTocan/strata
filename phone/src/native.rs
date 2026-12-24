//! The doors between the app's small Kotlin part and everything here.

use crate::{
    base::{base, begin},
    store::Store,
};
use jni::{
    EnvUnowned, JavaVM,
    errors::ThrowRuntimeExAndDefault,
    jni_sig, jni_str,
    objects::{JByteArray, JClass, JObject, JString},
    refs::Global,
    sys::{jboolean, jint},
};
use std::sync::OnceLock;

/// The Kotlin side of these doors.
static KOTLIN: OnceLock<Global<JClass<'static>>> = OnceLock::new();

/// Opens the record and starts the link. The activity and the job both call it, and only the first time counts.
#[unsafe(no_mangle)]
pub extern "system" fn Java_strata_Native_begin<'a>(mut env: EnvUnowned<'a>, class: JClass<'a>, context: JObject<'a>, start: JString<'a>) {
    env.with_env(|env| -> Result<(), jni::errors::Error> {
        if KOTLIN.get().is_none() {
            let context = env.new_global_ref(&context)?;
            // SAFETY: the machine lives as long as the process, and the reference to the application is never given back.
            unsafe { iroh::dns::install_android_jni_context(env.get_java_vm()?.get_raw().cast(), context.as_raw().cast()) };
            std::mem::forget(context);
            let _ = KOTLIN.set(env.new_global_ref(&class)?);
        }
        if let Err(error) = serde_json::from_str(&start.to_string()).map_err(Into::into).and_then(|start| begin(start, |start| Store::open(&start.file))) {
            log::error!("cannot begin: {error:#}");
        }
        Ok(())
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// Asks all computers for what is new, and comes back when they have answered.
#[unsafe(no_mangle)]
pub extern "system" fn Java_strata_Native_sync<'a>(_: EnvUnowned<'a>, _: JClass<'a>) {
    base().run.wait(base().link.clone().sync());
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_strata_Native_halt<'a>(_: EnvUnowned<'a>, _: JClass<'a>) {
    base().link.halt();
}

/// Reads the code in a picture from the camera, which is grey and `width` wide. Gives nothing when there is none.
#[unsafe(no_mangle)]
pub extern "system" fn Java_strata_Native_decode<'a>(mut env: EnvUnowned<'a>, _: JClass<'a>, grey: JByteArray<'a>, width: jint, height: jint) -> JString<'a> {
    env.with_env(|env| -> Result<JString<'a>, jni::errors::Error> {
        let grey = env.convert_byte_array(&grey)?;
        let (width, height) = (width as usize, height as usize);
        let mut picture = rqrr::PreparedImage::prepare_from_greyscale(width, height, |x, y| grey.get(y * width + x).copied().unwrap_or(0));
        let words = picture.detect_grids().into_iter().find_map(|grid| grid.decode().ok()).map(|(_, words)| words);
        match words {
            Some(words) => JString::from_str(env, words),
            None => Ok(JString::null()),
        }
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// What the camera has read. Says whether it was a code of Strata.
#[unsafe(no_mangle)]
pub extern "system" fn Java_strata_Native_scanned<'a>(mut env: EnvUnowned<'a>, _: JClass<'a>, link: JString<'a>) -> jboolean {
    env.with_env(|_| -> Result<jboolean, jni::errors::Error> { Ok(base().scanned(link.to_string())) })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// Asks the Kotlin side for something that only it can do, like the camera.
pub fn ask(what: &'static str) {
    let asked = JavaVM::singleton().and_then(|vm| {
        vm.attach_current_thread(|env| -> Result<(), jni::errors::Error> {
            let Some(class) = KOTLIN.get() else { return Ok(()) };
            let what = JString::from_str(env, what)?;
            env.call_static_method(class, jni_str!("asked"), jni_sig!("(Ljava/lang/String;)V"), &[(&what).into()])?;
            Ok(())
        })
    });
    if let Err(error) = asked {
        log::error!("{what} cannot be asked for: {error}");
    }
}
