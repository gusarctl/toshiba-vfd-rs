//! The FA00 words for the usual commands. All carry command and frequency
//! priority (bits 15 and 14). By the manuals, the drive then follows FA00
//! and FA01 whatever its CMOD and FMOD say (RS485 manual E6581657, 7.1;
//! instruction manual E6581595, 5.5 and 6.19), and the block write's
//! command word is written to FA00 (E6581657, 5.1.5). Unchecked on a
//! drive, the frequency in a block write in particular (the manual implies
//! it only by an example): the supported setup is CMOD = 2 and FMOD = 3.
//!
//! The priority lasts until a word without it, a power cycle, a reset or
//! TYP (factory settings); since every word here sets it again, only the
//! time between power-up and the first write is under CMOD and FMOD. An
//! input terminal set to 48/49 (forced local) still overrides it, and
//! emergency stop (bit 12) works without it.

use super::CommandFields;
use crate::Direction;

/// Run in `direction`, at the frequency of FA01 (or the block write).
pub fn run(direction: Direction) -> CommandFields {
    let mut command = with_priority();
    command.set_run(true);
    command.set_reverse(direction == Direction::Reverse);
    command
}

/// Stop along the deceleration ramp: the word with the run bit (10)
/// clear, so the drive ramps down by DEC. Unlike the `emergency_stop`
/// bit (12), no trip, no reset needed.
pub fn decelerate_to_stop() -> CommandFields {
    with_priority()
}

/// Stop by letting the motor coast.
pub fn coast_to_stop() -> CommandFields {
    let mut command = with_priority();
    command.set_coast_stop(true);
    command
}

/// Stop along the ramp with forced DC braking. The drive brakes for as
/// long as the bit is held and ignores F251/F252 meanwhile; sending
/// `decelerate_to_stop` right after releases it and starts the F252-timed
/// braking the drive then ends by itself (manual, 6.7 "DC braking", note 3).
pub fn dc_brake_to_stop() -> CommandFields {
    let mut command = with_priority();
    command.set_dc_braking(true);
    command
}

/// Clear a trip. The drive does not reply to this write.
pub fn reset_fault() -> CommandFields {
    let mut command = with_priority();
    command.set_fault_reset(true);
    command
}

fn with_priority() -> CommandFields {
    let mut command = CommandFields::default();
    command.set_command_priority(true);
    command.set_frequency_priority(true);
    command
}

#[cfg(test)]
mod tests {
    extern crate std;

    use super::*;
    use crate::Frequency;
    use crate::vf_nc3::VfNc3;
    use device_driver::{
        Block, Fieldset, FieldsetMetadata, RegisterInterface, RegisterInterfaceBase,
    };
    use std::vec::Vec;

    fn word(mut command: CommandFields) -> u16 {
        let bytes = command.as_slice_mut();
        u16::from_be_bytes([bytes[0], bytes[1]])
    }

    /// The words the firmware has always sent.
    #[test]
    fn commands_are_the_words_on_the_wire() {
        assert_eq!(word(run(Direction::Forward)), 0xC400);
        assert_eq!(word(run(Direction::Reverse)), 0xC600);
        assert_eq!(word(decelerate_to_stop()), 0xC000);
        assert_eq!(word(coast_to_stop()), 0xC800);
        assert_eq!(word(dc_brake_to_stop()), 0xC080);
        assert_eq!(word(reset_fault()), 0xE000);
    }

    /// Records the transactions a transport would make.
    #[derive(Default)]
    struct Recorder {
        writes: Vec<(u16, Vec<u8>)>,
        reads: Vec<(u16, usize)>,
        reply: Vec<u8>,
    }

    impl RegisterInterfaceBase for Recorder {
        type Error = ();
        type AddressType = u16;
    }

    impl RegisterInterface for Recorder {
        fn write_register(
            &mut self,
            address: u16,
            data: &mut [u8],
            _metadata: &FieldsetMetadata,
        ) -> Result<(), ()> {
            self.writes.push((address, data.to_vec()));
            Ok(())
        }

        fn read_register(
            &mut self,
            address: u16,
            data: &mut [u8],
            _metadata: &FieldsetMetadata,
        ) -> Result<(), ()> {
            self.reads.push((address, data.len()));
            data.copy_from_slice(&self.reply[..data.len()]);
            Ok(())
        }
    }

    #[test]
    fn a_start_is_one_block_write_of_command_and_frequency() {
        let mut drive = VfNc3::new(Recorder::default());
        let frequency = Frequency::from_hz(50).unwrap();
        drive
            .bulk_write()
            .with(|d| d.block_command().plan())
            .with(|d| d.block_frequency().plan())
            .execute(|(command, block_frequency)| {
                *command = run(Direction::Forward);
                block_frequency.set_frequency(frequency);
            })
            .unwrap();
        assert_eq!(
            drive.interface().writes,
            [(0x1870, std::vec![0xC4, 0x00, 0x13, 0x88])]
        );
    }

    #[test]
    fn frequency_and_status_are_one_read() {
        let mut drive = VfNc3::new(Recorder {
            reply: std::vec![0x13, 0x88, 0x04, 0x00],
            ..Recorder::default()
        });
        let (output, status) = drive
            .bulk_read()
            .with(|d| d.output_frequency().plan())
            .with(|d| d.status().plan())
            .execute()
            .unwrap();
        assert_eq!(drive.interface().reads, [(0xFD00, 4)]);
        assert_eq!(output.frequency(), Frequency::from_hz(50).unwrap());
        assert!(status.running());
        assert!(!status.tripped());
    }
}
