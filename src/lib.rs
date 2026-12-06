#![allow(clippy::missing_errors_doc, clippy::missing_panics_doc)]

pub mod assets;
pub mod catalog;
pub mod check;
pub mod cli;
pub mod comfy;
pub mod config;
pub mod depict;
pub mod desk;
pub mod follow;
pub mod guard;
pub mod hold;
pub mod http;
pub mod image_desk;
pub mod job;
pub mod join;
pub mod label;
pub mod lora_fill;
pub mod mcp;
pub mod model;
pub mod order;
pub mod pace;
pub mod picture;
pub mod refmod;
pub mod rewrite;
pub mod ripple;
pub mod shot;
pub mod still;
pub mod tags;
pub mod upscale;
pub mod voice;

pub use http::app;
