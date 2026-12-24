// Copyright (C) 2026 Mihawk-99
// SPDX-License-Identifier: GPL-3.0-or-later
use ash::vk;
use core::{ffi::CStr, fmt};

/// Why an operation stopped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// The driver does not provide this function.
    MissingFunction(&'static CStr),
    /// The driver does not provide this extension.
    MissingExtension(&'static CStr),
    /// The driver or the arguments do not allow the operation.
    Unsupported(&'static str),
    /// The wait ended first. The work may still be running.
    Timeout(&'static str),
    /// Any other result, including codes unknown to this crate.
    Vulkan {
        /// The function that returned it.
        call: &'static str,
        /// The unmodified code.
        result: vk::Result,
    },
}

/// Result of the operations in this crate.
pub type Result<T> = core::result::Result<T, Error>;

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingFunction(name) => write!(f, "missing function {}", text(name)),
            Self::MissingExtension(name) => write!(f, "missing extension {}", text(name)),
            Self::Unsupported(what) => write!(f, "unsupported {what}"),
            Self::Timeout(call) => write!(f, "{call} timeout"),
            Self::Vulkan { call, result } => write!(f, "{call} result={}", result.as_raw()),
        }
    }
}

impl core::error::Error for Error {}

fn text(name: &CStr) -> &str {
    name.to_str().unwrap_or("?")
}

pub(crate) trait Named<T> {
    fn named(self, call: &'static str) -> Result<T>;
}

impl<T> Named<T> for core::result::Result<T, vk::Result> {
    fn named(self, call: &'static str) -> Result<T> {
        self.map_err(|result| match result {
            vk::Result::TIMEOUT => Error::Timeout(call),
            _ => Error::Vulkan { call, result },
        })
    }
}
