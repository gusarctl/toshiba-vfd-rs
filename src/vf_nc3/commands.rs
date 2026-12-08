//! The FA00 words for the usual commands. They carry command and frequency
//! priority (bits 15 and 14), except `emergency_stop`, which follows the
//! manual's example with command priority only. With both priority bits
//! set, the drive follows FA00 and FA01 regardless of CMOD and FMOD
//! (RS485 manual E6581657, 7.1;
//! instruction manual E6581595, 5.5 and 6.19), and the block write's
//! command word is written to FA00 (E6581657, 5.1.5). Unchecked on a
//! drive, the frequency in a block write in particular (the manual implies
//! it only by an example): the supported setup is CMOD = 2 and FMOD = 3.
//!
//! The priority lasts until a word without it (e.g. one sent with
//! `Vfd::command` without bits 14 and 15), a power cycle, a reset or TYP
//! (factory settings). An input terminal set to 48/49 (forced local)
//! still overrides it, and
//! emergency stop (bit 12) works without it.

use super::CommandFields;
use crate::Direction;

/// Run in `direction`, at the frequency of FA01 (or the block write).
#[must_use = "a command word does nothing until sent, e.g. with `Vfd::command`"]
pub fn run(direction: Direction) -> CommandFields {
    let mut command = with_priority();
    command.set_run(true);
    command.set_reverse(direction == Direction::Reverse);
    command
}

/// Stop along the deceleration ramp: the word with the run bit (10)
/// clear, so the drive ramps down by DEC. Unlike the `emergency_stop`
/// bit (12), no trip, no reset needed.
#[must_use = "a command word does nothing until sent, e.g. with `Vfd::command`"]
pub fn decelerate_to_stop() -> CommandFields {
    with_priority()
}

/// Stop by letting the motor coast.
#[must_use = "a command word does nothing until sent, e.g. with `Vfd::command`"]
pub fn coast_to_stop() -> CommandFields {
    let mut command = with_priority();
    command.set_coast_stop(true);
    command
}

/// Trip the drive with FA00 bit 12. The drive reports an `E` trip, which
/// must be cleared with `Vfd::reset_fault` before running again.
/// The word is `0x9000`, as in E6581657, section 4.2: command priority
/// only, so it ends the frequency priority (bit 14) the other words set;
/// FA01 alone is then followed only with FMOD = 3, until the next of them.
#[must_use = "a command word does nothing until sent, e.g. with `Vfd::command`"]
pub fn emergency_stop() -> CommandFields {
    let mut command = CommandFields::default();
    command.set_command_priority(true);
    command.set_emergency_stop(true);
    command
}

/// Stop along the ramp with forced DC braking. The drive brakes for as
/// long as the bit is held, regardless of F250 (starting frequency) and
/// F252 (time), at the F251 current; sending `decelerate_to_stop` right
/// after releases it and starts the F252-timed braking the drive then
/// ends by itself. The instruction manual (6.7 "DC braking", note 3) says
/// this of input terminal function 22; that FA00 bit 7 acts the same is
/// the crate's reading, which the transactions here have relied on.
#[must_use = "a command word does nothing until sent, e.g. with `Vfd::command`"]
pub fn dc_brake_to_stop() -> CommandFields {
    let mut command = with_priority();
    command.set_dc_braking(true);
    command
}

/// Clear a trip. The drive does not reply to this write.
#[must_use = "a command word does nothing until sent, e.g. with `Vfd::command`"]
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
    use crate::test_support::Recorder;
    use crate::vf_nc3::VfNc3;
    use device_driver::{Block, Fieldset};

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

    #[test]
    fn emergency_stop_matches_the_manual() {
        assert_eq!(word(emergency_stop()), 0x9000);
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
            drive.interface().transactions,
            [("write", 0x1870, std::vec![0xC4, 0x00, 0x13, 0x88])]
        );
    }

    #[test]
    fn frequency_and_status_are_one_read() {
        let mut drive = VfNc3::new(Recorder::replying(&[0x13, 0x88, 0x04, 0x00]));
        let (output, status) = drive
            .bulk_read()
            .with(|d| d.output_frequency().plan())
            .with(|d| d.status().plan())
            .execute()
            .unwrap();
        assert_eq!(
            drive.interface().transactions,
            [("read", 0xFD00, std::vec![0; 4])]
        );
        assert_eq!(output.frequency(), Frequency::from_hz(50).unwrap());
        assert!(status.running());
        assert!(!status.tripped());
    }
}
