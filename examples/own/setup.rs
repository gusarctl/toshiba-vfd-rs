//! Sets a VF-nC3 up to be run over RS485 and checks each setting back.
//!
//! ```text
//! cargo run --example setup -- /dev/ttyUSB0 [address] [baud] [parity]
//! ```
//!
//! What `Vfd::start` needs is F870 = 1 and F871 = 3, which take effect
//! only after the drive is turned off and on (RS485 manual E6581657,
//! 5.1.5). Its command word carries FA00's command and frequency
//! priority, so the drive follows it whatever CMOD and FMOD say (7.1).
//! CMOD and FMOD are set to RS485 all the same, for the communication
//! time-out: F808 = 2 counts it while CMOD or FMOD selects RS485 (6.3),
//! and whether FA00's priority alone counts is unchecked on a drive.
//!
//! Each setting goes to the drive's EEPROM, good for about 10,000 writes
//! per parameter: one that the drive already holds is skipped. Run it
//! with the drive stopped: CMOD and FMOD can't be changed while it runs.

#[path = "rtu.rs"]
mod rtu;

use core::time::Duration;

use toshiba_vfd::vf_nc3::blocking::Vfd;
use toshiba_vfd::vf_nc3::parameters::{
    BlockWriteData, BlockWriteSlot, CommandMode, FrequencyMode, Setting, TimeoutAction,
    TimeoutCondition, block_write, command_mode, communication_timeout,
    communication_timeout_action, communication_timeout_condition, frequency_mode,
};

const SETTINGS: &[(&str, Setting)] = &[
    (
        "CMOD: run commands over RS485 (for F808)",
        command_mode(CommandMode::Rs485),
    ),
    (
        "FMOD: frequency over RS485 (for F808)",
        frequency_mode(FrequencyMode::Rs485),
    ),
    (
        "F870: block write 1 carries the command",
        block_write(BlockWriteSlot::First, BlockWriteData::Command),
    ),
    (
        "F871: block write 2 carries the frequency",
        block_write(BlockWriteSlot::Second, BlockWriteData::FrequencyCommand),
    ),
    // Without a time-out a drive keeps running after its master is gone.
    (
        "F803: communication time-out 1.0 s",
        match communication_timeout(Some(Duration::from_secs(1))) {
            Some(setting) => setting,
            None => panic!("1 s is in F803's range"),
        },
    ),
    (
        "F804: a time-out trips, coast stop",
        communication_timeout_action(TimeoutAction::TripCoastStop),
    ),
    (
        "F808: a time-out counts while CMOD/FMOD select RS485 and running",
        communication_timeout_condition(TimeoutCondition::WhileCommunicationSelectedAndRunning),
    ),
];

fn main() {
    if let Err(error) = run() {
        eprintln!("{error}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), rtu::Error> {
    const USAGE: &str = "setup <port> [address] [baud] [parity]";
    let args = rtu::args(USAGE);
    if !args.rest.is_empty() {
        eprintln!("usage: {USAGE}");
        std::process::exit(2);
    }
    let mut vfd = Vfd::new(rtu::Rtu::open(&args.port, args.serial, args.address)?);
    let mut block_write_changed = false;
    for (what, setting) in SETTINGS {
        if vfd.holds(*setting)? {
            println!("held     {what}");
            continue;
        }
        vfd.write_setting(*setting)?;
        if !vfd.holds(*setting)? {
            eprintln!("written, but the drive doesn't hold it: {what}");
            std::process::exit(1);
        }
        println!("written  {what}");
        block_write_changed |= what.starts_with("F87");
    }
    if block_write_changed {
        println!("turn the drive off and on: F870 and F871 take effect after that");
    }
    Ok(())
}
