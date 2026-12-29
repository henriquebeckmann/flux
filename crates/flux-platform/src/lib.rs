//! OS integration for the launcher daemon. Depends only on `flux-api`:
//!
//! * [`ipc`]: single-instance lock + control socket (`flux toggle|show|hide|quit`).
//! * [`desktop`]: the desktop entry portals need to identify the app.
//! * [`hotkey`]: global shortcut through the XDG GlobalShortcuts portal (Hyprland, KDE, GNOME…).
//! * [`browser`]: open a link in the browser that is already running.
//! * [`keyring`]: [`flux_api::SecretStore`] backed by the Secret Service (never plaintext).

pub mod apps;
pub mod browser;
pub mod clipboard;
pub mod desktop;
pub mod favicon;
pub mod files;
pub mod hotkey;
pub mod images;
pub mod ipc;
pub mod keyring;
pub mod paste;
pub mod shell;

pub use ipc::DaemonCommand;
pub use keyring::KeyringStore;
