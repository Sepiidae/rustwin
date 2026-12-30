//! Platform-neutral core for the rustwin shell: app discovery, search,
//! launching, and persisted state shared by the start menu, explorer and desktop.

pub mod apps;
pub mod copy;
pub mod filekind;
pub mod fsinfo;
pub mod launch;
pub mod search;
pub mod store;

pub use apps::{App, Folder, discover_apps};
pub use search::{score, search};
pub use store::{State, Store};
