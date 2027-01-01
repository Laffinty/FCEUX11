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
pub mod f19;
pub mod f20;
pub mod f21;
pub mod f40;
pub mod f41;
pub mod f43;
pub mod f44;
pub mod f45;
pub mod f46;
pub mod f47;
pub mod f48;
pub mod f49;
pub mod h01;
pub mod h02;
pub mod h03;
pub mod h04;
pub mod h05;
pub mod h11;
pub mod h12;
pub mod h06;
pub mod h07;
pub mod h08;
pub mod h09;
pub mod h10;
pub mod latch;
pub mod m90;
pub mod mmc3;
pub mod nrom;
pub mod vrc6;
