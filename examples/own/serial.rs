//! One VF-nC3 from a computer through a USB-RS485 adapter.
//!
//! ```text
//! cargo run --example serial -- /dev/ttyUSB0 [address] [baud] [parity] [command]
//! ```
//!
//! Commands: `status` (the default), `run <Hz>` (forward), `reverse <Hz>`,
//! `stop` (along the deceleration ramp), `reset` (clears a trip).
//!
//! The drive talks Modbus RTU only with F829 = 1, set on its panel; its
//! address is F802 (1–247; the broadcast address 0 is refused), its line
//! F800 and F801. `run` needs
//! F870 = 1 and F871 = 3 and a power cycle after them (`setup` writes
//! them). The status shows where the drive takes its commands and
//! frequency from now (FD45, FD46).

#[path = "rtu.rs"]
mod rtu;

use std::thread::sleep;

use toshiba_vfd::vf_nc3::RESET_SETTLE;
use toshiba_vfd::vf_nc3::blocking::Vfd;
use toshiba_vfd::{Direction, Frequency};

const USAGE: &str =
    "serial <port> [address] [baud] [parity] [status | run <Hz> | reverse <Hz> | stop | reset]";

fn main() {
    if let Err(error) = run() {
        eprintln!("{error}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), rtu::Error> {
    let args = rtu::args(USAGE);
    let mut vfd = Vfd::new(rtu::Rtu::open(&args.port, args.serial, args.address)?);
    let words: Vec<&str> = args.rest.iter().map(String::as_str).collect();
    match words[..] {
        [] | ["status"] => {}
        [direction @ ("run" | "reverse"), hz] => {
            let frequency = hz
                .parse()
                .ok()
                .and_then(Frequency::from_hz)
                .unwrap_or_else(|| exit(&format!("not a frequency in Hz: {hz}")));
            let direction = match direction {
                "run" => Direction::Forward,
                _ => Direction::Reverse,
            };
            if let Err(error) = vfd.start(direction, frequency) {
                // The reply may be what was lost: the motor may be running.
                vfd.decelerate_to_stop()?;
                return Err(error);
            }
        }
        ["stop"] => vfd.decelerate_to_stop()?,
        ["reset"] => {
            vfd.reset_fault()?;
            sleep(RESET_SETTLE);
        }
        _ => exit(USAGE),
    }
    let report = vfd.read_status()?;
    println!("output frequency: {}", report.frequency);
    println!("status:           {:?}", report.status);
    println!("trip:             {:?}", vfd.trip_code()?);
    println!("command source:   {:?}", vfd.command_source()?);
    println!("frequency source: {:?}", vfd.frequency_source()?);
    let monitor = vfd.read_monitor()?;
    println!(
        "current {} %, DC bus {} %, output voltage {} % of the rating",
        monitor.output_current, monitor.input_voltage, monitor.output_voltage
    );
    Ok(())
}

fn exit(message: &str) -> ! {
    eprintln!("{message}");
    std::process::exit(2);
}
