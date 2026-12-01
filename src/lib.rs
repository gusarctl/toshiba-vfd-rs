#![no_std]
#![doc = include_str!("../README.md")]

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
