//! Sets a VF-nC3 up to be run over RS485 (what `Vfd::start` needs) and
//! checks each setting back.
//!
//! ```text
//! cargo run --example setup -- /dev/ttyUSB0 [address] [baud] [parity]
//! ```
//!
//! Each setting goes to the drive's EEPROM, good for about 10,000 writes
//! per parameter: one that the drive already holds is skipped. Run it
//! with the drive stopped: CMOD and FMOD can't be changed while it runs.

#[path = "rtu/mod.rs"]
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
        "CMOD: run commands over RS485",
        command_mode(CommandMode::Rs485),
    ),
    (
        "FMOD: frequency over RS485",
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
        "F808: a time-out counts while running",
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
    }
    Ok(())
}
