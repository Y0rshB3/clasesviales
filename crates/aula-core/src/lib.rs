//! Núcleo de Aula Digital del Profesor.
//!
//! Este crate no depende de Tauri: lo usan la aplicación de escritorio
//! (`src-tauri`) y el puente de pruebas (`crates/aula-bridge`).

pub mod ai;
pub mod api;
pub mod backup;
pub mod browser;
pub mod classroom;
pub mod convert;
pub mod core;
pub mod db;
pub mod demo;
pub mod error;
pub mod guidetext;
pub mod update;
pub mod lawtext;
pub mod library;
pub mod live;
pub mod models;
pub mod online_video;
pub mod platform;
pub mod pptx;
pub mod repo;
pub mod screens;
pub mod slides;
pub mod starter;
pub mod util;

pub use crate::core::{Core, Paths, PrivateView};
pub use crate::error::{ApiError, AppError, AppResult};

#[cfg(test)]
mod integration_tests;
