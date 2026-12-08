//! The VF-nC3's serial line: its settings (F800, F801) and the timing a
//! transport needs from them: the gap between frames (manual, 3.1) and how
//! long a reply can take (Appendix 2).

use core::time::Duration;

/// F800. The drive goes no faster than 38400 bps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum BaudRate {
    Bps9600 = 3,
    Bps19200 = 4,
    Bps38400 = 5,
}

impl BaudRate {
    pub const fn bits_per_second(self) -> u32 {
        match self {
            BaudRate::Bps9600 => 9600,
            BaudRate::Bps19200 => 19200,
            BaudRate::Bps38400 => 38400,
        }
    }
}

/// F801.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum Parity {
    None = 0,
    Even = 1,
    Odd = 2,
}

/// The drive's processing time after a request: reads, and writes to the
/// registers kept in RAM (see `write_processing_max`).
pub const PROCESSING_MAX: Duration = Duration::from_millis(15);

/// The drive's processing time after a write that goes to its EEPROM:
/// a parameter (`parameters::Setting`, or `VfNc3`'s parameter registers),
/// FA03 or FA65–FA80.
pub const EEPROM_PROCESSING_MAX: Duration = Duration::from_millis(50);

/// The processing time after a write starting at `register`: the
/// parameters (communication numbers below 0x1000), FA03 and FA65–FA80
/// go to EEPROM (manual, the command parameter table), everything else
/// stays in RAM. A read always takes `PROCESSING_MAX`.
pub const fn write_processing_max(register: u16) -> Duration {
    match register {
        0x0000..=0x0FFF | 0xFA03 | 0xFA65..=0xFA80 => EEPROM_PROCESSING_MAX,
        _ => PROCESSING_MAX,
    }
}

/// The line as the drive's F800 and F801 set it. The drive takes one stop
/// bit and sends two (manual, 2): `transmission` is a frame sent to it,
/// `reply_transmission` one it sends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct Serial {
    pub baud_rate: BaudRate,
    pub parity: Parity,
}

impl Serial {
    /// One byte sent to the drive: start, 8 data bits, parity, one stop
    /// bit.
    pub const fn byte_time(self) -> Duration {
        self.transmission(1)
    }

    /// The silence that ends a frame, 3.5 bytes. Every frame on the bus
    /// must be at least this far from the one before, a reply to another
    /// drive included, or the drives read the two as one frame.
    pub const fn frame_gap(self) -> Duration {
        Duration::from_nanos(self.nanos(7, 1) / 2)
    }

    /// `bytes` sent to the drive, one stop bit each.
    pub const fn transmission(self, bytes: usize) -> Duration {
        Duration::from_nanos(self.nanos(bytes as u64, 1))
    }

    /// `bytes` the drive sends, two stop bits each.
    pub const fn reply_transmission(self, bytes: usize) -> Duration {
        Duration::from_nanos(self.nanos(bytes as u64, 2))
    }

    /// From the first byte of a request to the last byte of its reply, at
    /// most: both frames, the gap and `processing` (`PROCESSING_MAX` or
    /// `EEPROM_PROCESSING_MAX`). Holds with the drive's F805
    /// (communication waiting time) at its default 0.
    pub const fn response_time(
        self,
        request_bytes: usize,
        reply_bytes: usize,
        processing: Duration,
    ) -> Duration {
        self.transmission(request_bytes)
            .saturating_add(self.frame_gap())
            .saturating_add(processing)
            .saturating_add(self.reply_transmission(reply_bytes))
    }

    /// Start, 8 data bits, the parity bit if any, `stop_bits`.
    const fn bits_per_byte(self, stop_bits: u64) -> u64 {
        let parity = match self.parity {
            Parity::None => 0,
            Parity::Even | Parity::Odd => 1,
        };
        1 + 8 + parity + stop_bits
    }

    /// `bytes` on the line in nanoseconds, rounded up.
    const fn nanos(self, bytes: u64, stop_bits: u64) -> u64 {
        let bits = bytes * self.bits_per_byte(stop_bits) * 1_000_000_000;
        let rate = self.baud_rate.bits_per_second() as u64;
        bits.div_ceil(rate)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LINE: Serial = Serial {
        baud_rate: BaudRate::Bps38400,
        parity: Parity::None,
    };

    #[test]
    fn parameters_and_panel_settings_go_to_eeprom() {
        assert_eq!(write_processing_max(0x0009), EEPROM_PROCESSING_MAX);
        assert_eq!(write_processing_max(0x0880), EEPROM_PROCESSING_MAX);
        assert_eq!(write_processing_max(0xFA03), EEPROM_PROCESSING_MAX);
        assert_eq!(write_processing_max(0xFA65), EEPROM_PROCESSING_MAX);
        assert_eq!(write_processing_max(0xFA00), PROCESSING_MAX);
        assert_eq!(write_processing_max(0x1870), PROCESSING_MAX);
    }

    #[test]
    fn appendix_2_example() {
        // 19200 bps, 8 bytes, 11 bits: 4.6 ms.
        let line = Serial {
            baud_rate: BaudRate::Bps19200,
            parity: Parity::Even,
        };
        assert_eq!(line.transmission(8).as_micros(), 4583);
    }

    #[test]
    fn the_gap_is_about_1_ms_at_38400() {
        assert_eq!(LINE.byte_time().as_micros(), 260);
        assert_eq!(LINE.frame_gap().as_micros(), 911);
    }

    #[test]
    fn a_read_of_the_monitor_answers_within_23_ms() {
        // A 6-register read: 8-byte request (10 bits a byte), 17-byte
        // reply (11: the drive sends two stop bits).
        let time = LINE.response_time(8, 17, PROCESSING_MAX);
        assert_eq!(time.as_micros(), 22_864);
    }

    /// Manual, 2: 12 bits a byte from the drive with parity, 11 to it.
    #[test]
    fn the_drive_sends_two_stop_bits() {
        let line = Serial {
            baud_rate: BaudRate::Bps19200,
            parity: Parity::Even,
        };
        assert_eq!(line.reply_transmission(8).as_micros(), 5000);
        assert_eq!(LINE.reply_transmission(1).as_micros(), 286);
    }
}
