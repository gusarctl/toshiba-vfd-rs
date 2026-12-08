//! Runs the README's usage example, which on its own is only compiled
//! (by `cargo test --doc`): the README block stays plain Rust to copy,
//! and the transport it needs lives here.

// README example: start
use toshiba_vfd::device_driver::RegisterInterface;
use toshiba_vfd::vf_nc3::blocking::Vfd;
use toshiba_vfd::{Direction, Frequency};

fn run<T: RegisterInterface<AddressType = u16>>(transport: T) -> Result<(), T::Error> {
    let mut vfd = Vfd::new(transport);
    if let Err(error) = vfd.start(Direction::Forward, Frequency::from_hz(25).unwrap()) {
        // The reply may be what was lost: the motor may be running.
        vfd.decelerate_to_stop()?;
        return Err(error);
    }
    let status = vfd.read_status();
    vfd.decelerate_to_stop()?;
    println!("output frequency {}", status?.frequency);
    Ok(())
}
// README example: end

use toshiba_vfd::device_driver::{FieldsetMetadata, RegisterInterfaceBase};

/// Records the writes and fails the reads or the first write, if told to.
#[derive(Default)]
struct Drive {
    writes: Vec<(u16, Vec<u8>)>,
    reads: usize,
    failing_reads: bool,
    failing_first_write: bool,
}

impl RegisterInterfaceBase for Drive {
    type Error = ();
    type AddressType = u16;
}

impl RegisterInterface for Drive {
    fn write_register(
        &mut self,
        address: u16,
        data: &mut [u8],
        _: &FieldsetMetadata,
    ) -> Result<(), ()> {
        self.writes.push((address, data.to_vec()));
        // The write went out; its reply is what's lost.
        if self.failing_first_write && self.writes.len() == 1 {
            Err(())
        } else {
            Ok(())
        }
    }

    fn read_register(&mut self, _: u16, data: &mut [u8], _: &FieldsetMetadata) -> Result<(), ()> {
        self.reads += 1;
        data.fill(0);
        if self.failing_reads { Err(()) } else { Ok(()) }
    }
}

/// The README shows this file's example as it is.
#[test]
fn the_readme_shows_this_example() {
    // A checkout with core.autocrlf has CRLF line ends: compare in LF.
    let source = include_str!("readme_example.rs").replace("\r\n", "\n");
    let readme = include_str!("../README.md").replace("\r\n", "\n");
    const START: &str = "// README example: start\n";
    let start = source.find(START).unwrap() + START.len();
    let end = source.find("// README example: end\n").unwrap();
    assert!(readme.contains(&source[start..end]));
}

#[test]
fn the_example_runs_and_stops() {
    let mut drive = Drive::default();
    run(&mut drive).unwrap();
    assert_eq!(drive.writes.len(), 2);
    assert_eq!(drive.writes[1], (0xFA00, vec![0xC0, 0x00]));
}

/// The stop goes out even when the status read fails.
#[test]
fn the_example_stops_after_a_failed_read() {
    let mut drive = Drive {
        failing_reads: true,
        ..Drive::default()
    };
    assert_eq!(run(&mut drive), Err(()));
    assert_eq!(drive.writes.len(), 2);
    assert_eq!(drive.writes[1], (0xFA00, vec![0xC0, 0x00]));
}

/// The stop goes out even when the start's reply is lost, straight after
/// it.
#[test]
fn the_example_stops_after_a_failed_start() {
    let mut drive = Drive {
        failing_first_write: true,
        ..Drive::default()
    };
    assert_eq!(run(&mut drive), Err(()));
    assert_eq!(drive.writes.len(), 2);
    assert_eq!(drive.writes[0].0, 0x1870);
    assert_eq!(drive.writes[1], (0xFA00, vec![0xC0, 0x00]));
    assert_eq!(drive.reads, 0);
}
