//! Board modules: one per mapper family the crate implements.
//!
//! Each module is a pure state machine — it owns its allocation and returns a
//! [`crate::plan::Plan`] of bus effects, and nothing else. The C ABI in
//! [`crate::ffi`] is the only thing that hands these to C++.

pub mod addrlatch;
pub mod f01;
pub mod f02;
pub mod f03;
pub mod f04;
pub mod f05;
pub mod f06;
pub mod f07;
pub mod f11;
pub mod f12;
pub mod f14;
pub mod f15;
pub mod f40;
pub mod f41;
pub mod f47;
pub mod f48;
pub mod latch;
pub mod m90;
pub mod mmc3;
pub mod nrom;
pub mod vrc6;
