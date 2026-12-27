//! The parts of thermopro-monitor that do not depend on the web server:
//! decoding the thermometers' advertisements, scanning for them, the config
//! file, the live readings, the history store and the air conditioner
//! client. The server binary and the Apple apps build on this crate.

// Without a Bluetooth backend the decoder and the scanner side of Live go unused.
#![cfg_attr(
    not(any(target_os = "linux", target_vendor = "apple")),
    allow(dead_code)
)]

pub mod aircon;
pub mod clothes;
pub mod collector;
pub mod config;
pub mod demo;
pub mod export;
pub mod figures;
pub mod frame;
mod history_view;
pub mod ingestion;
pub mod live;
pub mod memory;
pub mod model;
pub mod plan_editor;
pub mod remote;
pub mod scanner;
pub mod service;
pub mod store;
pub mod temtop;
pub mod view;
pub mod weather;
