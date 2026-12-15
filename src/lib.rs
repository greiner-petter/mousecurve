//! mousecurve shapes mouse acceleration with Raw Accel compatible curves.
//!
//! One binary does everything: `mousecurve` opens the window and
//! `mousecurve engine` runs in the background (as a systemd user service) and
//! applies the active profile to every mouse. The two never talk about
//! settings directly. The window writes files in `~/.config/mousecurve`, and
//! the engine reloads them when they change. The engine only reports back
//! through a local socket: which mice it handles and, while a window is open,
//! how fast the mouse is moving.

pub mod accel;
pub mod config;
pub mod ipc;
