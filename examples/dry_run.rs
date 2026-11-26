//! A transport that sends nothing: it prints the Modbus request each
//! operation would make and answers every read with zeros. Shows what a
//! real transport receives and the order of the transactions.
//!
//! `cargo run --example dry_run`

use toshiba_vfd::device_driver::{FieldsetMetadata, RegisterInterface, RegisterInterfaceBase};
use toshiba_vfd::vf_nc3::blocking::Vfd;
use toshiba_vfd::{Direction, Frequency};

/// A real transport puts these on the line as Modbus RTU frames: the
/// drive's address, the function, these bytes, the CRC.
struct DryRun;

#[derive(Debug)]
struct Never;

impl RegisterInterfaceBase for DryRun {
    type Error = Never;
    type AddressType = u16;
}

impl RegisterInterface for DryRun {
    fn write_register(
        &mut self,
        address: u16,
        data: &mut [u8],
        _metadata: &FieldsetMetadata,
    ) -> Result<(), Never> {
        let registers = data.len() / 2;
        if registers == 1 {
            println!("0x06 write {address:04X}: {data:02X?}");
        } else {
            println!("0x10 write {registers} from {address:04X}: {data:02X?}");
        }
        Ok(())
    }

    fn read_register(
        &mut self,
        address: u16,
        data: &mut [u8],
        _metadata: &FieldsetMetadata,
    ) -> Result<(), Never> {
        println!("0x03 read {} from {address:04X}", data.len() / 2);
        data.fill(0);
        Ok(())
    }
}

fn main() {
    let mut vfd = Vfd::new(DryRun);
    let frequency = Frequency::from_hz(25).expect("25 Hz fits the register");
    vfd.start(Direction::Forward, frequency).unwrap();
    let report = vfd.read_status().unwrap();
    println!("output frequency {:?}", report.frequency);
    vfd.decelerate_to_stop().unwrap();
}
