//! System media controls: what they can ask for, and the version for this
//! system.

use std::time::Duration;

#[cfg(not(target_os = "android"))]
mod desktop;
#[cfg(not(target_os = "android"))]
pub use desktop::Media;

#[cfg(target_os = "android")]
pub use crate::android::media::Media;

#[derive(Debug, Clone)]
pub enum Event {
    Play,
    Pause,
    Toggle,
    Next,
    Previous,
    Stop,
    SeekBy(f64),
    SetPosition(Duration),
    SetVolume(f64),
    Raise,
    Quit,
}
