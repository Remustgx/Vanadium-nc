//! Cœur indépendant de l'interface : capacités du contrôleur, transport,
//! traducteur de lignes (natif / émulé) et tampon de réception.

pub mod caps;
pub mod cycles;
pub mod translate;
pub mod transport;
pub mod window;

pub use caps::Capabilities;
#[cfg(test)]
pub use caps::Firmware;
