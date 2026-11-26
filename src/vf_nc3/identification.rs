//! Identification (Modbus function 0x2B, MEI type 0x0E; manual, 5.1.7):
//! the manufacturer, the model and the firmware version as text.

use core::fmt;

/// The function code.
pub const FUNCTION: u8 = 0x2B;

/// The MEI type of "read device identification".
const MEI_TYPE: u8 = 0x0E;

/// Read device ID code 01: the basic objects (manufacturer, model,
/// version), all in one reply.
const BASIC: u8 = 0x01;

/// The request's bytes after the function code.
pub(super) const REQUEST: [u8; 3] = [MEI_TYPE, BASIC, 0x00];

/// The longest reply the manual's objects make, with room to spare.
pub(super) const REPLY_MAX: usize = 64;

/// ASCII text of at most `N` bytes, as the drive sends it.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Ascii<const N: usize> {
    bytes: [u8; N],
    len: u8,
}

impl<const N: usize> Ascii<N> {
    fn new(text: &[u8]) -> Option<Self> {
        if text.len() > N || !text.is_ascii() {
            return None;
        }
        let mut bytes = [0; N];
        bytes[..text.len()].copy_from_slice(text);
        Some(Self {
            bytes,
            len: text.len() as u8,
        })
    }

    pub fn as_str(&self) -> &str {
        core::str::from_utf8(&self.bytes[..usize::from(self.len)]).expect("checked ASCII when made")
    }
}

impl<const N: usize> fmt::Display for Ascii<N> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl<const N: usize> fmt::Debug for Ascii<N> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self.as_str(), f)
    }
}

#[cfg(feature = "defmt")]
impl<const N: usize> defmt::Format for Ascii<N> {
    fn format(&self, f: defmt::Formatter) {
        defmt::write!(f, "{=str}", self.as_str())
    }
}

/// What the drive says it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct Identification {
    /// "TOSHIBA".
    pub manufacturer: Ascii<16>,
    /// e.g. "VFnC3-2007P" (manual, Appendix 3).
    pub model: Ascii<24>,
    /// Four digits: "0100" is version 100.
    pub version: Ascii<4>,
}

impl Identification {
    /// The reply's bytes after the function code; `None` unless it is the
    /// manual's: MEI 0x0E, code 01, no more frames, objects 0, 1, 2.
    pub(super) fn parse(reply: &[u8]) -> Option<Self> {
        let (&[mei, code, _conformity, more, _next, count], mut objects) =
            reply.split_first_chunk::<6>()?;
        if mei != MEI_TYPE || code != BASIC || more != 0 || count != 3 {
            return None;
        }
        let mut texts: [&[u8]; 3] = [&[]; 3];
        for (id, text) in texts.iter_mut().enumerate() {
            let (&[object, len], rest) = objects.split_first_chunk::<2>()?;
            if usize::from(object) != id || rest.len() < usize::from(len) {
                return None;
            }
            let (value, rest) = rest.split_at(usize::from(len));
            *text = value;
            objects = rest;
        }
        if !objects.is_empty() {
            return None;
        }
        Some(Self {
            manufacturer: Ascii::new(texts[0])?,
            model: Ascii::new(texts[1])?,
            version: Ascii::new(texts[2])?,
        })
    }
}

#[cfg(test)]
mod tests {
    extern crate std;

    use super::*;
    use std::vec::Vec;

    /// The manual's reply (5.1.7), after the function code.
    pub fn manual_reply() -> Vec<u8> {
        let mut reply = std::vec![0x0E, 0x01, 0x01, 0x00, 0x00, 0x03];
        reply.extend_from_slice(&[0x00, 7]);
        reply.extend_from_slice(b"TOSHIBA");
        reply.extend_from_slice(&[0x01, 11]);
        reply.extend_from_slice(b"VFnC3-2007P");
        reply.extend_from_slice(&[0x02, 4]);
        reply.extend_from_slice(b"0100");
        reply
    }

    #[test]
    fn the_manuals_reply_parses() {
        let identification = Identification::parse(&manual_reply()).unwrap();
        assert_eq!(identification.manufacturer.as_str(), "TOSHIBA");
        assert_eq!(identification.model.as_str(), "VFnC3-2007P");
        assert_eq!(identification.version.as_str(), "0100");
    }

    #[test]
    fn a_reply_not_the_manuals_doesnt() {
        let reply = manual_reply();
        assert_eq!(Identification::parse(&reply[..reply.len() - 1]), None);
        let mut longer = reply.clone();
        longer.push(0);
        assert_eq!(Identification::parse(&longer), None);
        let mut more_frames = reply.clone();
        more_frames[3] = 0xFF;
        assert_eq!(Identification::parse(&more_frames), None);
    }
}
