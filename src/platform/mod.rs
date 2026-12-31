//! What differs between operating systems outside the interface: opening
//! files and links, file dialogs, the music folder. Both versions offer the
//! same functions.

#[cfg(not(target_os = "android"))]
mod desktop;
#[cfg(not(target_os = "android"))]
pub use desktop::*;

#[cfg(target_os = "android")]
pub use crate::android::platform::*;
