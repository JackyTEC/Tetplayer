//! Getting the app's folder ready before anything else runs: what came in
//! the package is unpacked where the rest of the app expects files, and the
//! programs Tetplayer brings along get the names others know them by.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Duration;

pub struct Places {
    /// The app's private folder.
    pub data: PathBuf,
    pub cache: PathBuf,
    /// Where Android put the native programs; nothing else may be run.
    pub programs: PathBuf,
    /// The storage people see, usually /storage/emulated/0.
    pub storage: PathBuf,
    pub apk: PathBuf,
    /// Changes with every install.
    pub build: String,
}

static PLACES: OnceLock<Places> = OnceLock::new();

/// Called once, before any other thread runs.
pub fn set_places(p: Places) {
    std::env::set_var("TETPLAYER_DATA", &p.data);
    std::env::set_var("HOME", &p.data);
    std::env::set_var("TMPDIR", &p.cache);
    std::env::set_var("XDG_CACHE_HOME", &p.cache);
    std::env::set_var("SSL_CERT_FILE", p.data.join("certificates.pem"));
    let _ = PLACES.set(p);
}

pub fn places() -> &'static Places {
    PLACES.get().expect("set when the app starts")
}

pub fn run() {
    let p = places();
    for (what, r) in [
        ("unpack", unpack(p)),
        ("certificates", certificates(p)),
        ("tools", link_tools(p)),
    ] {
        if let Err(e) = r {
            log::error!("Setting up ({what}): {e}");
        }
    }
    move_plugin_data(p);
}

/// Python's own parts that are different for every kind of processor.
const PYTHON_NATIVE: &str = if cfg!(target_arch = "aarch64") {
    "python-arm64-v8a"
} else {
    "python-x86_64"
};

/// The package keeps files under `assets/`; these go to the same place in
/// the data folder: `bundled/` (languages, themes, plugins, a font) and
/// `python/`, which the parts for this processor go into as well.
fn unpack(p: &Places) -> io::Result<()> {
    let stamp = p.data.join("unpacked");
    if fs::read_to_string(&stamp).is_ok_and(|s| s == p.build) {
        return Ok(());
    }
    let _ = fs::remove_file(&stamp);
    for old in ["bundled", "python"] {
        let _ = fs::remove_dir_all(p.data.join(old));
    }
    let mut zip = zip::ZipArchive::new(fs::File::open(&p.apk)?)?;
    let mut n = 0;
    for i in 0..zip.len() {
        let mut f = zip.by_index(i)?;
        let Some(name) = f.enclosed_name() else {
            continue;
        };
        let Ok(name) = name.strip_prefix("assets") else {
            continue;
        };
        let to = match name.strip_prefix(PYTHON_NATIVE) {
            Ok(rest) => p.data.join("python").join(rest),
            Err(_) if name.starts_with("bundled") || name.starts_with("python") => {
                p.data.join(name)
            }
            Err(_) => continue,
        };
        if f.is_dir() {
            continue;
        }
        if let Some(dir) = to.parent() {
            fs::create_dir_all(dir)?;
        }
        io::copy(&mut f, &mut fs::File::create(&to)?)?;
        n += 1;
    }
    log::info!("Unpacked {n} files");
    fs::write(stamp, &p.build)
}

/// Android keeps the certificates it trusts in a folder; Python and our own
/// lookups want them in one file.
fn certificates(p: &Places) -> io::Result<()> {
    let to = p.data.join("certificates.pem");
    let fresh = fs::metadata(&to)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.elapsed().ok())
        .is_some_and(|age| age < Duration::from_secs(7 * 86_400));
    if fresh {
        return Ok(());
    }
    // Since Android 14 they are updated separately from the system.
    let dir = [
        "/apex/com.android.conscrypt/cacerts",
        "/system/etc/security/cacerts",
    ]
    .into_iter()
    .find(|d| fs::read_dir(d).is_ok_and(|mut r| r.next().is_some()))
    .ok_or_else(|| io::Error::other("no certificates on this phone"))?;
    let mut out = Vec::new();
    for e in fs::read_dir(dir)?.flatten() {
        let Ok(text) = fs::read_to_string(e.path()) else {
            continue;
        };
        // After the certificate the files repeat it in words.
        let mut inside = false;
        for line in text.lines() {
            inside |= line.starts_with("-----BEGIN CERTIFICATE");
            if inside {
                writeln!(out, "{line}")?;
            }
            inside &= !line.starts_with("-----END CERTIFICATE");
        }
    }
    let tmp = to.with_extension("tmp");
    fs::write(&tmp, out)?;
    fs::rename(tmp, to)
}

/// The folder with the programs under their own names.
pub fn bin_dir() -> PathBuf {
    places().data.join("bin")
}

/// The bundled Python, ready to be given a program.
pub fn python() -> std::process::Command {
    let p = places();
    let mut c = std::process::Command::new(bin_dir().join("python3"));
    c.env("PYTHONHOME", p.data.join("python"))
        // Written next to every file otherwise, for programs run once.
        .env("PYTHONDONTWRITEBYTECODE", "1")
        .env("LD_LIBRARY_PATH", &p.programs);
    c
}

/// Android only runs programs from the package, and only unpacks files
/// called lib*.so from it. Links give them back their names. The folder
/// they point to changes with every update.
fn link_tools(p: &Places) -> io::Result<()> {
    let bin = bin_dir();
    fs::create_dir_all(&bin)?;
    for name in ["python3", "ffmpeg", "ffprobe", "qjs"] {
        let program = p.programs.join(format!("lib{name}.so"));
        let link = bin.join(name);
        let _ = fs::remove_file(&link);
        if program.is_file() {
            std::os::unix::fs::symlink(program, link)?;
        }
    }
    Ok(())
}

/// Plugins keep their files where people can reach them, once Tetplayer may
/// use that folder. Until then they are in the private one; bring them over.
fn move_plugin_data(p: &Places) {
    let from = p.data.join("plugin-data");
    let Some(to) = crate::paths::user_dir().map(|d| d.join("plugin-data")) else {
        return;
    };
    let Ok(plugins) = fs::read_dir(&from) else {
        return;
    };
    for e in plugins.flatten() {
        let dest = to.join(e.file_name());
        let empty = |d: &Path| fs::read_dir(d).map_or(true, |mut r| r.next().is_none());
        if empty(&e.path()) || !empty(&dest) {
            continue;
        }
        // Another storage device, so copy and then delete.
        match copy_dir(&e.path(), &dest) {
            Ok(()) => {
                let _ = fs::remove_dir_all(e.path());
            }
            Err(err) => log::warn!("Could not move {}: {err}", e.path().display()),
        }
    }
}

fn copy_dir(from: &Path, to: &Path) -> io::Result<()> {
    fs::create_dir_all(to)?;
    for e in fs::read_dir(from)? {
        let e = e?;
        let dest = to.join(e.file_name());
        if e.file_type()?.is_dir() {
            copy_dir(&e.path(), &dest)?;
        } else {
            fs::copy(e.path(), dest)?;
        }
    }
    Ok(())
}
