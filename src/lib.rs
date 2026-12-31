//! ditch-windows: leave Windows for Linux and keep your stuff.
//!
//! The program decides *what* to save and *how* to put it back. It leaves
//! storage and encryption to [restic](https://restic.net), and app installation
//! to winget.
//!
//! Start reading at [`engine::Engine`], which runs a list of
//! [`modules::Module`]s, one for each thing that can be saved. The command line
//! (`main.rs`) and the full-screen interface ([`tui`]) are two front ends for
//! that same engine. [`platform`] is the only place that touches the registry
//! or calls the Windows API, so everything else also builds and is tested on
//! Linux.
//!
//! `docs/ARCHITECTURE.md` explains how the parts fit together, with diagrams.

pub mod config;
pub mod demo;
pub mod engine;
pub mod lang;
pub mod manifest;
pub mod modules;
pub mod paths;
pub mod platform;
pub mod proc;
pub mod restic;
pub mod restore_files;
pub mod storage;
pub mod tui;
pub mod util;
