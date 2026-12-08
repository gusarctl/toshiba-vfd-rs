//! One VF-nC3 from a computer through a USB-RS485 adapter, the Modbus
//! frames by `rmodbus` (`rtu.rs`). The `serial` example does the same and
//! more with frames of its own.
//!
//! ```text
//! cargo run --example rmodbus -- /dev/ttyUSB0 [address] [status | run <Hz> | stop]
//! ```
//!
//! The drive's factory line, 19200 bps and even parity (F800, F801); it
//! talks Modbus RTU only with F829 = 1, its address is F802. `run` needs
//! the settings the `setup` example writes.

mod rtu;

use toshiba_vfd::vf_nc3::blocking::Vfd;
use toshiba_vfd::vf_nc3::serial::{BaudRate, Parity, Serial};
use toshiba_vfd::{Direction, Frequency};

const LINE: Serial = Serial {
    baud_rate: BaudRate::Bps19200,
    parity: Parity::Even,
};

const USAGE: &str = "usage: rmodbus <port> [address] [status | run <Hz> | stop]";

fn main() {
    if let Err(error) = run() {
        eprintln!("{error}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), rtu::Error> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    let (port, address, command) = match words[..] {
        [port] => (port, 1, &[][..]),
        [port, address, ref command @ ..] if address.parse::<u8>().is_ok() => {
            (port, address.parse().unwrap(), command)
        }
        [port, ref command @ ..] => (port, 1, command),
        [] => exit(USAGE),
    };
    // 0 is the broadcast address: every drive acts on it, none answers.
    if !(1..=247).contains(&address) {
        exit(&format!("not one drive's address (1–247): {address}"));
    }
    let mut vfd = Vfd::new(rtu::Rtu::open(port, LINE, address)?);
    match command {
        [] | ["status"] => {}
        ["run", hz] => {
            let frequency = hz
                .parse()
                .ok()
                .and_then(Frequency::from_hz)
                .unwrap_or_else(|| exit(&format!("not a frequency in Hz: {hz}")));
            if let Err(error) = vfd.start(Direction::Forward, frequency) {
                // The reply may be what was lost: the motor may be running.
                vfd.decelerate_to_stop()?;
                return Err(error);
            }
        }
        ["stop"] => vfd.decelerate_to_stop()?,
        _ => exit(USAGE),
    }
    let report = vfd.read_status()?;
    println!("output frequency: {}", report.frequency);
    println!("status:           {:?}", report.status);
    Ok(())
}

fn exit(message: &str) -> ! {
    eprintln!("{message}");
    std::process::exit(2);
}
