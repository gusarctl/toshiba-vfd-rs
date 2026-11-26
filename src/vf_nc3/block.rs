//! Block write and read (Modbus function 0x17; manual, 5.1.6): FA00 and
//! FA01 written through block write data 1–2 (0x1870, 0x1871) and the
//! data F875–F879 select read back (0x1875 on), in one transaction. The
//! drive's F870 = 1 and F871 = 3 make the write data the command and the
//! frequency, as for `Vfd::start`.

use super::CommandFields;
use crate::Frequency;

/// The function code.
pub const FUNCTION: u8 = 0x17;

const READ_START: u16 = 0x1875;
const WRITE_START: u16 = 0x1870;

/// The request's bytes after the function code, reading `words` (2–5).
pub(super) fn request(words: usize, command: CommandFields, frequency: Frequency) -> [u8; 13] {
    assert!((2..=5).contains(&words), "the drive reads back 2–5 words");
    let [read_high, read_low] = READ_START.to_be_bytes();
    let [write_high, write_low] = WRITE_START.to_be_bytes();
    let [command_high, command_low] = <[u8; 2]>::from(command);
    let [frequency_high, frequency_low] = u16::from(frequency).to_be_bytes();
    [
        read_high,
        read_low,
        0,
        words as u8,
        write_high,
        write_low,
        0,
        2,
        4,
        command_high,
        command_low,
        frequency_high,
        frequency_low,
    ]
}

/// The reply's bytes after the function code: a byte count, then `words`
/// big-endian words. `None` otherwise.
pub(super) fn parse<const N: usize>(reply: &[u8]) -> Option<[u16; N]> {
    let (&count, data) = reply.split_first()?;
    if usize::from(count) != 2 * N || data.len() != 2 * N {
        return None;
    }
    let mut words = [0; N];
    let (pairs, _) = data.as_chunks::<2>();
    for (word, &pair) in words.iter_mut().zip(pairs) {
        *word = u16::from_be_bytes(pair);
    }
    Some(words)
}
