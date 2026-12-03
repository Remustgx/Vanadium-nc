//! Core independent of the interface: controller capabilities, transport,
//! line translator (native / emulated) and receive buffer.

pub mod axes;
pub mod caps;
pub mod comp;
pub mod cycles;
pub mod translate;
pub mod usermacro;
pub mod wheel;
pub mod yaml;
pub mod transport;
pub mod window;

pub use caps::{Capabilities, Firmware, SettingsStyle};
