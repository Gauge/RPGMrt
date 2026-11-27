//! Managed runtime adapters share the application's operating-system layer.

#[cfg(target_os = "linux")]
pub(super) use crate::platform::linux::runtime::*;
#[cfg(target_os = "windows")]
pub(super) use crate::platform::windows::runtime::*;
