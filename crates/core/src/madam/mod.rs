// SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0

//! Authority: WO 94/10644, Tables 1.0–1.7 (Spryte control and source formats).
//!
//! Cel descriptors, source decoding, raster requests and literal frame storage.
//! The control port has its own player_bus module, independent of cel work.

pub mod ccb;
pub mod cel;
pub mod fence_fifo;
pub mod frame;
pub mod internal;
pub mod pixel;
pub mod player_bus;
pub mod ppmp;
pub mod ram_sets;
pub mod raster;
pub mod trace;
