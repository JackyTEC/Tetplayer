//! The border with Java. `Native.java` declares the functions at the top;
//! the ones at the bottom call `Shell.java`.

use jni::objects::{GlobalRef, JClass, JObject, JString, JValue};
use jni::sys::{jboolean, jfloat, jint, jlong};
use jni::{JNIEnv, JavaVM};
use std::path::PathBuf;
use std::sync::OnceLock;
use std::time::Duration;

use super::{keys, media, platform, send, setup, Msg};
use crate::media::Event as Media;
use crate::mobile::Insets;

struct Java {
    vm: JavaVM,
    shell: GlobalRef,
}

static JAVA: OnceLock<Java> = OnceLock::new();

fn text(env: &mut JNIEnv, s: &JString) -> Option<String> {
    if s.is_null() {
        return None;
    }
    env.get_string(s).ok().map(Into::into)
}

// --- from Java ---

#[no_mangle]
pub extern "system" fn Java_io_github_jackytec_tetplayer_Native_start(
    mut env: JNIEnv,
    _: JClass,
    shell: JClass,
    data: JString,
    cache: JString,
    programs: JString,
    storage: JString,
    apk: JString,
    build: JString,
    storage_access: jboolean,
) {
    android_logger::init_once(
        android_logger::Config::default()
            .with_tag("tetplayer")
            .with_max_level(log::LevelFilter::Info),
    );
    std::panic::set_hook(Box::new(|p| {
        log::error!("{p}\n{}", std::backtrace::Backtrace::force_capture());
        // Without this thread the page would just stop answering.
        if std::thread::current().name() == Some("tetplayer") {
            std::process::abort();
        }
    }));
    let (Ok(vm), Ok(shell)) = (env.get_java_vm(), env.new_global_ref(shell)) else {
        log::error!("Could not hold on to Java");
        return;
    };
    let _ = JAVA.set(Java { vm, shell });
    let mut path = |s: &JString| PathBuf::from(text(&mut env, s).unwrap_or_default());
    setup::set_places(setup::Places {
        data: path(&data),
        cache: path(&cache),
        programs: path(&programs),
        storage: path(&storage),
        apk: path(&apk),
        build: text(&mut env, &build).unwrap_or_default(),
    });
    platform::set_storage_access(storage_access != 0);
    super::start();
}

#[no_mangle]
pub extern "system" fn Java_io_github_jackytec_tetplayer_Native_surface(
    env: JNIEnv,
    _: JClass,
    surface: JObject,
    width: jint,
    height: jint,
    scale: jfloat,
) {
    // SAFETY: both pointers come straight from Java for this call.
    let window = unsafe {
        ndk::native_window::NativeWindow::from_surface(
            env.get_raw().cast(),
            surface.as_raw().cast(),
        )
    };
    if let Some(w) = window {
        send(Msg::Surface(w, [width as u32, height as u32], scale));
    }
}

#[no_mangle]
pub extern "system" fn Java_io_github_jackytec_tetplayer_Native_surfaceGone(_: JNIEnv, _: JClass) {
    let (tx, rx) = crossbeam_channel::bounded(1);
    send(Msg::SurfaceGone(tx));
    // Android takes the surface away when this returns. The limit is well
    // under the five seconds after which it calls an app frozen.
    let _ = rx.recv_timeout(Duration::from_secs(3));
}

#[no_mangle]
pub extern "system" fn Java_io_github_jackytec_tetplayer_Native_visible(
    _: JNIEnv,
    _: JClass,
    visible: jboolean,
) {
    send(Msg::Visible(visible != 0));
}

#[no_mangle]
pub extern "system" fn Java_io_github_jackytec_tetplayer_Native_insets(
    _: JNIEnv,
    _: JClass,
    top: jint,
    bottom: jint,
    left: jint,
    right: jint,
    keyboard: jint,
) {
    send(Msg::Insets(Insets {
        top: top as f32,
        bottom: bottom as f32,
        left: left as f32,
        right: right as f32,
        keyboard: keyboard as f32,
    }));
}

#[no_mangle]
pub extern "system" fn Java_io_github_jackytec_tetplayer_Native_touch(
    _: JNIEnv,
    _: JClass,
    phase: jint,
    id: jint,
    x: jfloat,
    y: jfloat,
    first: jboolean,
) {
    use egui::TouchPhase as P;
    send(Msg::Touch {
        phase: match phase {
            0 => P::Start,
            1 => P::Move,
            2 => P::End,
            _ => P::Cancel,
        },
        id: id as u64,
        at: egui::pos2(x, y),
        first: first != 0,
    });
}

#[no_mangle]
pub extern "system" fn Java_io_github_jackytec_tetplayer_Native_scroll(
    _: JNIEnv,
    _: JClass,
    x: jfloat,
    y: jfloat,
    dx: jfloat,
    dy: jfloat,
) {
    send(Msg::Scroll(egui::pos2(x, y), egui::vec2(dx, dy)));
}

#[no_mangle]
pub extern "system" fn Java_io_github_jackytec_tetplayer_Native_compose(
    mut env: JNIEnv,
    _: JClass,
    s: JString,
) {
    if let Some(s) = text(&mut env, &s) {
        send(Msg::Compose(s));
    }
}

#[no_mangle]
pub extern "system" fn Java_io_github_jackytec_tetplayer_Native_commit(
    mut env: JNIEnv,
    _: JClass,
    s: JString,
) {
    if let Some(s) = text(&mut env, &s) {
        send(Msg::Commit(s));
    }
}

#[no_mangle]
pub extern "system" fn Java_io_github_jackytec_tetplayer_Native_key(
    _: JNIEnv,
    _: JClass,
    code: jint,
    down: jboolean,
    repeat: jint,
    meta: jint,
) {
    let modifiers = keys::modifiers(meta);
    send(Msg::Modifiers(modifiers));
    let Some(key) = keys::key(code) else {
        return;
    };
    let down = down != 0;
    if down && modifiers.command {
        // Android leaves these to the text box, which here is egui's.
        match key {
            egui::Key::C => return send(Msg::Event(egui::Event::Copy)),
            egui::Key::X => return send(Msg::Event(egui::Event::Cut)),
            egui::Key::V => return send(Msg::Event(egui::Event::Paste(paste()))),
            _ => {}
        }
    }
    send(Msg::Event(egui::Event::Key {
        key,
        physical_key: None,
        pressed: down,
        repeat: repeat > 0,
        modifiers,
    }));
}

#[no_mangle]
pub extern "system" fn Java_io_github_jackytec_tetplayer_Native_back(_: JNIEnv, _: JClass) {
    send(Msg::Back);
}

#[no_mangle]
pub extern "system" fn Java_io_github_jackytec_tetplayer_Native_media(
    _: JNIEnv,
    _: JClass,
    what: jint,
    millis: jlong,
) {
    media::pressed(match what {
        0 => Media::Play,
        1 => Media::Pause,
        2 => Media::Toggle,
        3 => Media::Next,
        4 => Media::Previous,
        5 => Media::Stop,
        6 => Media::SetPosition(Duration::from_millis(millis.max(0) as u64)),
        7 => Media::SeekBy(millis as f64 / 1000.0),
        _ => return,
    });
}

#[no_mangle]
pub extern "system" fn Java_io_github_jackytec_tetplayer_Native_link(
    mut env: JNIEnv,
    _: JClass,
    s: JString,
) {
    if let Some(s) = text(&mut env, &s) {
        send(Msg::Link(s));
    }
}

#[no_mangle]
pub extern "system" fn Java_io_github_jackytec_tetplayer_Native_files(
    mut env: JNIEnv,
    _: JClass,
    s: JString,
) {
    if let Some(s) = text(&mut env, &s) {
        send(Msg::Files(s.lines().map(PathBuf::from).collect()));
    }
}

#[no_mangle]
pub extern "system" fn Java_io_github_jackytec_tetplayer_Native_picked(
    mut env: JNIEnv,
    _: JClass,
    s: JString,
) {
    platform::picked(text(&mut env, &s).map(PathBuf::from));
}

#[no_mangle]
pub extern "system" fn Java_io_github_jackytec_tetplayer_Native_storage(
    _: JNIEnv,
    _: JClass,
    access: jboolean,
) {
    platform::set_storage_access(access != 0);
    super::wake();
}

// --- to Java ---

/// Called once by the app's own thread, which talks to Java all the time.
pub fn keep_attached() {
    if let Some(j) = JAVA.get() {
        if let Err(e) = j.vm.attach_current_thread_permanently() {
            log::error!("Could not attach to Java: {e}");
        }
    }
}

fn shell<R>(
    name: &str,
    f: impl FnOnce(&mut JNIEnv, &JClass) -> jni::errors::Result<R>,
) -> Option<R> {
    let j = JAVA.get()?;
    let mut env = j.vm.attach_current_thread().ok()?;
    // SAFETY: the reference is to the class handed to `start`. `JClass` does
    // not delete it when dropped.
    let class = unsafe { JClass::from_raw(j.shell.as_obj().as_raw()) };
    // In a frame of its own, because this thread never returns to Java and
    // its references would pile up.
    let r = env.with_local_frame(16, |env| f(env, &class));
    if env.exception_check().unwrap_or(false) {
        let _ = env.exception_describe();
        let _ = env.exception_clear();
    }
    r.map_err(|e| log::warn!("{name}: {e}")).ok()
}

fn call(name: &str) {
    shell(name, |env, c| {
        env.call_static_method(c, name, "()V", &[]).map(|_| ())
    });
}

fn call_text(name: &str, s: &str) {
    shell(name, |env, c| {
        let s = env.new_string(s)?;
        env.call_static_method(c, name, "(Ljava/lang/String;)V", &[(&s).into()])
            .map(|_| ())
    });
}

fn call_flag(name: &str, on: bool) {
    shell(name, |env, c| {
        env.call_static_method(c, name, "(Z)V", &[JValue::Bool(on.into())])
            .map(|_| ())
    });
}

fn ask_text(name: &str) -> String {
    shell(name, |env, c| {
        let r = env
            .call_static_method(c, name, "()Ljava/lang/String;", &[])?
            .l()?;
        let s = JString::from(r);
        Ok(text(env, &s).unwrap_or_default())
    })
    .unwrap_or_default()
}

/// Calls something that opens another app. False if nothing could.
fn opens(name: &str, s: &str) -> bool {
    shell(name, |env, c| {
        let s = env.new_string(s)?;
        env.call_static_method(c, name, "(Ljava/lang/String;)Z", &[(&s).into()])?
            .z()
    })
    .unwrap_or(false)
}

pub fn keyboard(show: bool) {
    call_flag("keyboard", show);
}

pub fn bars(light: bool) {
    call_flag("bars", light);
}

pub fn haptic() {
    call("haptic");
}

pub fn leave() {
    call("leave");
}

pub fn restart() {
    call("restart");
}

pub fn copy(s: &str) {
    call_text("copy", s);
}

pub fn paste() -> String {
    ask_text("paste")
}

pub fn open_url(url: &str) -> bool {
    opens("openUrl", url)
}

pub fn open_file(path: &str) -> bool {
    opens("openFile", path)
}

pub fn open_folder(path: &str) -> bool {
    opens("openFolder", path)
}

pub fn pick_image() {
    call("pickImage");
}

pub fn ask_storage() {
    call("askStorage");
}

/// Memory cards and USB drives.
pub fn cards() -> Vec<PathBuf> {
    ask_text("cards").lines().map(PathBuf::from).collect()
}

pub fn work(s: &str) {
    call_text("work", s);
}

pub fn track(title: &str, artist: &str, album: &str, cover: &str, millis: i64) {
    shell("track", |env, c| {
        let (title, artist) = (env.new_string(title)?, env.new_string(artist)?);
        let (album, cover) = (env.new_string(album)?, env.new_string(cover)?);
        env.call_static_method(
            c,
            "track",
            "(Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;J)V",
            &[
                (&title).into(),
                (&artist).into(),
                (&album).into(),
                (&cover).into(),
                JValue::Long(millis),
            ],
        )
        .map(|_| ())
    });
}

pub fn playback(state: i32, position: i64) {
    shell("playback", |env, c| {
        env.call_static_method(
            c,
            "playback",
            "(IJ)V",
            &[JValue::Int(state), JValue::Long(position)],
        )
        .map(|_| ())
    });
}
