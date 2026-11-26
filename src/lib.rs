#![no_std]

//! Toshiba TOSVERT inverters over their RS485 communication: a module per
//! model with its registers as types and the usual operations, and what
//! the models share. Supported: VF-nC3 (`vf_nc3`). Other TOSVERT series
//! use the same communication numbers but may differ in bits and block
//! writes — not checked.
//!
//! Any transport works: implement `device_driver::RegisterInterfaceBase`
//! (`AddressType = u16`) and `RegisterInterface` or `AsyncRegisterInterface`
//! for it. A read or write of `data.len() / 2` adjacent registers from
//! `address` is one transaction — with Modbus RTU, function 0x03 to read,
//! 0x06 to write one register, 0x10 to write several. Bytes are
//! big-endian, as on the wire.
//!
//! Beyond registers, a transport may implement `UnansweredWrite` (the fault
//! reset and broadcast writes, which no drive answers) and `RawFunction`
//! (block write and read, 0x17; identification, 0x2B), each blocking or
//! async. Every model's operations come blocking (`blocking::Vfd`) and
//! async (`asynch::Vfd`).
//!
//! Feature `defmt`: `defmt::Format` for every type. Only for ELF targets —
//! on macOS (Mach-O) the build stops with an explanation.

// defmt puts every interned string in a section of its own; a Mach-O
// object holds at most 255, and this crate's register map (300+ fieldsets
// and enums, each with a `defmt::Format`) has more. ELF has no such limit,
// so the feature works on the embedded targets defmt is for.
#[cfg(all(feature = "defmt", target_vendor = "apple"))]
compile_error!(
    "toshiba-vfd's `defmt` feature needs an ELF target (e.g. thumbv7em-none-eabihf): \
     a Mach-O object can't hold the sections defmt makes for this register map. \
     Build the host (macOS) without it."
);

mod transport;
mod types;

pub mod vf_nc3;

#[cfg(test)]
mod test_support;

pub use transport::{
    AsyncRawFunction, AsyncUnansweredWrite, RawFunction, ReplyError, UnansweredWrite,
};
pub use types::{Current, Direction, Frequency, Percent, Power, SignedPercent, Voltage};

/// The `device-driver` the maps are generated with: the transport traits
/// (`RegisterInterfaceBase`, `AsyncRegisterInterface`, …) to implement.
pub use device_driver;
