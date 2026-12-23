//! Core independent of the interface: controller capabilities, transport,
//! line translator (native / emulated) and receive buffer.

pub mod axes;
pub mod caps;
pub mod comp;
pub mod cycles;
pub mod lathe;
pub mod translate;
pub mod transport;
pub mod usermacro;
pub mod wheel;
pub mod window;
pub mod yaml;

pub use caps::{Capabilities, Firmware, SettingsStyle};
