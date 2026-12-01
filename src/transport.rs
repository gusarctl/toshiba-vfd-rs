//! What a transport implements beyond `device-driver`'s register traits:
//! each comes blocking and async, like `RegisterInterface` and
//! `AsyncRegisterInterface`.
//!
//! The async traits here and `device-driver`'s `AsyncRegisterInterface`
//! carry no `Send` bound, nor do the futures of `asynch::Vfd`: fine for
//! embassy and other single-threaded executors, but not spawnable on a
//! multi-threaded tokio runtime as they are.

use crate::device_driver::RegisterInterfaceBase;

/// A register write the drive doesn't answer: the fault reset (FA00 with
/// bit 13), and any write to the broadcast address. A transport that
/// waits for every reply needs this to send it.
pub trait UnansweredWrite: RegisterInterfaceBase<AddressType = u16> {
    /// Sends the write of `data` (big-endian, `data.len() / 2` registers)
    /// from `register` and returns without waiting for a reply.
    fn write_unanswered(&mut self, register: u16, data: &[u8]) -> Result<(), Self::Error>;
}

/// `UnansweredWrite`, async.
///
/// No `Send` bound on its future (see the module docs).
#[allow(async_fn_in_trait)]
pub trait AsyncUnansweredWrite: RegisterInterfaceBase<AddressType = u16> {
    /// See `UnansweredWrite::write_unanswered`.
    async fn write_unanswered(&mut self, register: u16, data: &[u8]) -> Result<(), Self::Error>;
}

/// A Modbus function that isn't a plain register read or write: block
/// write and read (0x17) and identification (0x2B).
pub trait RawFunction: RegisterInterfaceBase<AddressType = u16> {
    /// Sends `function` with `request` (the bytes between the function
    /// code and the CRC), reads the reply's bytes between the function
    /// code and the CRC into `reply` and returns how many there were. A
    /// reply longer than `reply`, or an exception reply, is the
    /// transport's error.
    fn raw_function(
        &mut self,
        function: u8,
        request: &[u8],
        reply: &mut [u8],
    ) -> Result<usize, Self::Error>;
}

/// `RawFunction`, async.
///
/// No `Send` bound on its future (see the module docs).
#[allow(async_fn_in_trait)]
pub trait AsyncRawFunction: RegisterInterfaceBase<AddressType = u16> {
    /// See `RawFunction::raw_function`.
    async fn raw_function(
        &mut self,
        function: u8,
        request: &[u8],
        reply: &mut [u8],
    ) -> Result<usize, Self::Error>;
}

/// The error of an operation whose reply the crate parses itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
#[non_exhaustive]
pub enum ReplyError<E> {
    /// The transport's.
    Transport(E),
    /// The drive answered, but not as the manual says it does.
    Malformed,
}

impl<E> From<E> for ReplyError<E> {
    fn from(error: E) -> Self {
        ReplyError::Transport(error)
    }
}

impl<E: core::fmt::Display> core::fmt::Display for ReplyError<E> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            ReplyError::Transport(error) => write!(f, "transport: {error}"),
            ReplyError::Malformed => f.write_str("reply not as the manual describes"),
        }
    }
}

impl<E: core::error::Error + 'static> core::error::Error for ReplyError<E> {
    fn source(&self) -> Option<&(dyn core::error::Error + 'static)> {
        match self {
            ReplyError::Transport(error) => Some(error),
            ReplyError::Malformed => None,
        }
    }
}

#[cfg(test)]
mod tests {
    extern crate std;

    use super::ReplyError;
    use core::error::Error;
    use core::fmt;
    use std::string::ToString;

    #[derive(Debug)]
    struct Timeout;

    impl fmt::Display for Timeout {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("timeout")
        }
    }

    impl Error for Timeout {}

    #[test]
    fn the_transport_error_is_the_source() {
        let error = ReplyError::Transport(Timeout);
        assert_eq!(error.to_string(), "transport: timeout");
        assert_eq!(error.source().unwrap().to_string(), "timeout");
        let malformed = ReplyError::<Timeout>::Malformed;
        assert!(malformed.source().is_none());
    }
}
