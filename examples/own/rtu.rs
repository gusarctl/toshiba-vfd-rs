//! Modbus RTU to one VF-nC3 over a serial port (a USB-RS485 adapter that
//! switches the line's direction by itself): functions 03, 06 and 0x10,
//! the CRC, the drive's reply times from `vf_nc3::serial`. Shared by the
//! `serial` and `setup` examples; no Modbus crate needed.

use std::io::{self, Read, Write};
use std::thread::sleep;
use std::time::Duration;

use serialport::SerialPort;
use toshiba_vfd::UnansweredWrite;
use toshiba_vfd::device_driver::{FieldsetMetadata, RegisterInterface, RegisterInterfaceBase};
use toshiba_vfd::vf_nc3::Exception;
use toshiba_vfd::vf_nc3::serial::{BaudRate, PROCESSING_MAX, Parity, Serial, write_processing_max};

/// What a USB adapter and the OS add to the drive's reply time.
const ADAPTER_LATENCY: Duration = Duration::from_millis(50);

#[derive(Debug)]
pub enum Error {
    Io(io::Error),
    /// No reply, or not all of it, in time.
    Timeout,
    /// A reply from another address, of another function, of the wrong
    /// length, with a bad CRC, or to a write it doesn't echo.
    InvalidReply,
    /// The drive refused the request.
    Exception(Exception),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Io(error) => write!(f, "serial port: {error}"),
            Error::Timeout => f.write_str("no reply from the drive in time"),
            Error::InvalidReply => f.write_str("a reply that isn't the drive's answer"),
            Error::Exception(exception) => write!(f, "the drive refused: {exception:?}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<io::Error> for Error {
    fn from(error: io::Error) -> Self {
        match error.kind() {
            io::ErrorKind::TimedOut => Error::Timeout,
            _ => Error::Io(error),
        }
    }
}

impl From<serialport::Error> for Error {
    fn from(error: serialport::Error) -> Self {
        Error::Io(error.into())
    }
}

pub struct Rtu {
    port: Box<dyn SerialPort>,
    serial: Serial,
    address: u8,
}

impl Rtu {
    /// The drive at Modbus `address` (its F802) on `path`, with the line its
    /// F800 and F801 set.
    pub fn open(path: &str, serial: Serial, address: u8) -> Result<Self, Error> {
        let parity = match serial.parity {
            Parity::None => serialport::Parity::None,
            Parity::Even => serialport::Parity::Even,
            Parity::Odd => serialport::Parity::Odd,
        };
        let port = serialport::new(path, serial.baud_rate.bits_per_second())
            .parity(parity)
            .stop_bits(serialport::StopBits::One)
            .data_bits(serialport::DataBits::Eight)
            .open()?;
        Ok(Self {
            port,
            serial,
            address,
        })
    }

    /// Sends `request` (address, function and data; the CRC is added) and
    /// reads a reply of `reply_len` bytes, CRC included, into the front of
    /// `reply`.
    fn transact(
        &mut self,
        request: &[u8],
        reply: &mut [u8],
        reply_len: usize,
        processing: Duration,
    ) -> Result<(), Error> {
        let frame = seal(request);
        let timeout = self
            .serial
            .response_time(frame.len(), reply_len, processing)
            .saturating_add(ADAPTER_LATENCY);
        self.port.set_timeout(timeout)?;
        self.port.clear(serialport::ClearBuffer::Input)?;
        self.port.write_all(&frame)?;
        // An exception reply is 5 bytes: read those, then the rest.
        self.port.read_exact(&mut reply[..5])?;
        let result = if reply[0] != request[0] {
            Err(Error::InvalidReply)
        } else if reply[1] == request[1] | 0x80 {
            if crc16(&reply[..3]).to_le_bytes() == reply[3..5] {
                Err(Error::Exception(Exception::from_code(reply[2])))
            } else {
                Err(Error::InvalidReply)
            }
        } else if reply[1] != request[1] {
            Err(Error::InvalidReply)
        } else {
            self.port.read_exact(&mut reply[5..reply_len])?;
            let (body, crc) = reply[..reply_len].split_at(reply_len - 2);
            if crc16(body).to_le_bytes() == *crc {
                Ok(())
            } else {
                Err(Error::InvalidReply)
            }
        };
        // The next frame on the bus must not run into this one.
        sleep(self.serial.frame_gap());
        result
    }
}

/// Whether a write's reply echoes `request` (address and function first):
/// the register and, for 06, the value, for 0x10 the register count. Both
/// are the four bytes after the function code.
fn echoes(request: &[u8], reply: &[u8]) -> bool {
    request.get(2..6).is_some() && request.get(2..6) == reply.get(2..6)
}

/// Function 06 for one register, 0x10 for several: address, function and
/// data, without the CRC.
fn write_request(address: u8, register: u16, data: &[u8]) -> Vec<u8> {
    let [high, low] = register.to_be_bytes();
    if data.len() == 2 {
        let mut request = vec![address, 0x06, high, low];
        request.extend_from_slice(data);
        return request;
    }
    let count = (data.len() / 2) as u8;
    let mut request = vec![address, 0x10, high, low, 0, count, data.len() as u8];
    request.extend_from_slice(data);
    request
}

impl RegisterInterfaceBase for Rtu {
    type Error = Error;
    type AddressType = u16;
}

impl RegisterInterface for Rtu {
    fn write_register(
        &mut self,
        register: u16,
        data: &mut [u8],
        _metadata: &FieldsetMetadata,
    ) -> Result<(), Error> {
        let request = write_request(self.address, register, data);
        // A write's reply, 06 and 0x10 alike: address, function, 4 bytes, CRC.
        let mut reply = [0u8; 8];
        self.transact(&request, &mut reply, 8, write_processing_max(register))?;
        if !echoes(&request, &reply) {
            return Err(Error::InvalidReply);
        }
        Ok(())
    }

    fn read_register(
        &mut self,
        register: u16,
        data: &mut [u8],
        _metadata: &FieldsetMetadata,
    ) -> Result<(), Error> {
        let [high, low] = register.to_be_bytes();
        let count = (data.len() / 2) as u8;
        let request = [self.address, 0x03, high, low, 0, count];
        // Address, function, byte count, the data, CRC.
        let reply_len = 5 + data.len();
        let mut reply = vec![0u8; reply_len];
        self.transact(&request, &mut reply, reply_len, PROCESSING_MAX)?;
        if usize::from(reply[2]) != data.len() {
            return Err(Error::InvalidReply);
        }
        data.copy_from_slice(&reply[3..3 + data.len()]);
        Ok(())
    }
}

impl UnansweredWrite for Rtu {
    fn write_unanswered(&mut self, register: u16, data: &[u8]) -> Result<(), Error> {
        let frame = seal(&write_request(self.address, register, data));
        self.port.write_all(&frame)?;
        self.port.flush()?;
        // The drive takes no other frame while it processes this one.
        sleep(
            self.serial
                .transmission(frame.len())
                .saturating_add(PROCESSING_MAX)
                .saturating_add(self.serial.frame_gap()),
        );
        Ok(())
    }
}

/// `request` with its CRC appended, low byte first.
fn seal(request: &[u8]) -> Vec<u8> {
    let mut frame = request.to_vec();
    frame.extend_from_slice(&crc16(request).to_le_bytes());
    frame
}

/// CRC-16/MODBUS.
fn crc16(data: &[u8]) -> u16 {
    let mut crc = 0xFFFFu16;
    for &byte in data {
        crc ^= u16::from(byte);
        for _ in 0..8 {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ 0xA001
            } else {
                crc >> 1
            };
        }
    }
    crc
}

/// The command line shared by the examples: `<port> [address] [baud]
/// [parity]`, then whatever the example takes. The defaults: address 1
/// (the drive's F802, 1–247: 0 is the broadcast address, which every
/// drive acts on and none answers, so it's refused), and the factory line,
/// 19200 bps, even parity.
pub struct Args {
    pub port: String,
    pub address: u8,
    pub serial: Serial,
    pub rest: Vec<String>,
}

/// The addresses of one drive (F802); 0 is the broadcast address.
pub const DRIVE_ADDRESSES: std::ops::RangeInclusive<u8> = 1..=247;

pub fn args(usage: &str) -> Args {
    let mut args = std::env::args().skip(1);
    let Some(port) = args.next() else {
        eprintln!("usage: {usage}");
        std::process::exit(2);
    };
    let rest: Vec<String> = args.collect();
    let mut rest = rest.into_iter().peekable();
    let mut take = |parse: &dyn Fn(&str) -> bool| match rest.peek() {
        Some(word) if parse(word) => rest.next(),
        _ => None,
    };
    let address = take(&|word| word.parse::<u8>().is_ok()).map_or(1, |word| word.parse().unwrap());
    if !DRIVE_ADDRESSES.contains(&address) {
        eprintln!("not one drive's address (1–247): {address}");
        std::process::exit(2);
    }
    let baud_rate = match take(&|word| matches!(word, "9600" | "19200" | "38400")).as_deref() {
        Some("9600") => BaudRate::Bps9600,
        Some("38400") => BaudRate::Bps38400,
        _ => BaudRate::Bps19200,
    };
    let parity = match take(&|word| matches!(word, "none" | "even" | "odd")).as_deref() {
        Some("none") => Parity::None,
        Some("odd") => Parity::Odd,
        _ => Parity::Even,
    };
    Args {
        port,
        address,
        serial: Serial { baud_rate, parity },
        rest: rest.collect(),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn crc_of_a_read_request() {
        // 01 03 0000 000A goes out with C5 CD.
        assert_eq!(super::crc16(&[0x01, 0x03, 0x00, 0x00, 0x00, 0x0A]), 0xCDC5);
    }

    #[test]
    fn a_write_reply_must_echo_the_request() {
        let single = super::write_request(1, 0xFA00, &[0xC0, 0x00]);
        assert!(super::echoes(
            &single,
            &[1, 0x06, 0xFA, 0x00, 0xC0, 0x00, 0, 0]
        ));
        assert!(!super::echoes(
            &single,
            &[1, 0x06, 0xFA, 0x01, 0xC0, 0x00, 0, 0]
        ));
        assert!(!super::echoes(
            &single,
            &[1, 0x06, 0xFA, 0x00, 0xC4, 0x00, 0, 0]
        ));
        let block = super::write_request(1, 0x1870, &[0xC4, 0x00, 0x09, 0xC4]);
        assert!(super::echoes(
            &block,
            &[1, 0x10, 0x18, 0x70, 0x00, 0x02, 0, 0]
        ));
        assert!(!super::echoes(
            &block,
            &[1, 0x10, 0x18, 0x70, 0x00, 0x01, 0, 0]
        ));
    }
}
