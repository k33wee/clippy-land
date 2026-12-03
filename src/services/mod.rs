//! Connections to the desktop: clipboard, keyboard injection, toplevel
//! tracking, and the shared privileged Wayland connection they ride on.

pub mod clipboard;
pub mod keyboard;
pub mod toplevel;
pub mod wayland;
