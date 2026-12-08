//! Modbus RTU to one VF-nC3 over a serial port (a USB-RS485 adapter that
//! switches the line's direction by itself). `rmodbus` builds the request
//! frames and checks the replies; this adds the serial port and the
//! drive's reply times from `vf_nc3::serial`.

use std::io::{self, Read, Write};
use std::thread::sleep;
use std::time::Duration;

use rmodbus::client::ModbusRequest;
use rmodbus::{ErrorKind, ModbusProto, guess_response_frame_len};
use serialport::SerialPort;
use toshiba_vfd::UnansweredWrite;
use toshiba_vfd::device_driver::{FieldsetMetadata, RegisterInterface, RegisterInterfaceBase};
use toshiba_vfd::vf_nc3::Exception;
use toshiba_vfd::vf_nc3::serial::{PROCESSING_MAX, Parity, Serial, write_processing_max};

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

/// The port at `path` with the line the drive's F800 and F801 set.
fn open_port(path: &str, serial: Serial) -> Result<Box<dyn SerialPort>, Error> {
    let parity = match serial.parity {
        Parity::None => serialport::Parity::None,
        Parity::Even => serialport::Parity::Even,
        Parity::Odd => serialport::Parity::Odd,
    };
    Ok(serialport::new(path, serial.baud_rate.bits_per_second())
        .parity(parity)
        .stop_bits(serialport::StopBits::One)
        .data_bits(serialport::DataBits::Eight)
        .open()?)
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
        Ok(Self {
            port: open_port(path, serial)?,
            serial,
            address,
        })
    }

    /// Sends `request` (a whole frame) and reads the reply, which
    /// `parse` then checks against it; `reply_len` is the answer's length,
    /// CRC included, for the time-out, and `processing` the drive's time to
    /// answer.
    fn transact(
        &mut self,
        request: &[u8],
        reply_len: usize,
        processing: Duration,
    ) -> Result<Vec<u8>, Error> {
        let timeout = self
            .serial
            .response_time(request.len(), reply_len, processing)
            .saturating_add(ADAPTER_LATENCY);
        self.port.set_timeout(timeout)?;
        self.port.clear(serialport::ClearBuffer::Input)?;
        self.port.write_all(request)?;
        // Address, function and a third byte tell the reply's length.
        let mut reply = vec![0u8; 3];
        let read = self
            .port
            .read_exact(&mut reply)
            .map_err(Error::from)
            .and_then(|()| {
                let len = guess_response_frame_len(&reply, ModbusProto::Rtu)
                    .map_err(|_| Error::InvalidReply)?;
                reply.resize(usize::from(len), 0);
                self.port.read_exact(&mut reply[3..])?;
                Ok(())
            });
        // The next frame on the bus must not run into this one.
        sleep(self.serial.frame_gap());
        read.map(|()| reply)
    }

    fn request(&self) -> ModbusRequest {
        ModbusRequest::new(self.address, ModbusProto::Rtu)
    }
}

/// An `rmodbus` error about `reply`: the drive's exception, or a reply
/// that isn't the answer.
fn reply_error(error: ErrorKind, reply: &[u8]) -> Error {
    if error.is_modbus_error() {
        Error::Exception(Exception::from_code(reply[2]))
    } else {
        Error::InvalidReply
    }
}

/// Whether a write's reply echoes `request` (address and function first):
/// the register and, for 06, the value, for 0x10 the register count. Both
/// are the four bytes after the function code.
fn echoes(request: &[u8], reply: &[u8]) -> bool {
    request.get(2..6).is_some() && request.get(2..6) == reply.get(2..6)
}

/// A read's `reply` to `request` into `data`. rmodbus checks the CRC,
/// address and function, but takes a reply with more words than asked for
/// (it stops at those) and panics on one with none, so the byte count is
/// checked here first.
fn read_words(request: &ModbusRequest, reply: &[u8], data: &mut [u8]) -> Result<(), Error> {
    request
        .parse_ok(reply)
        .map_err(|error| reply_error(error, reply))?;
    if reply.get(2).map(|&count| usize::from(count)) != Some(data.len()) {
        return Err(Error::InvalidReply);
    }
    let mut values: Vec<u16> = Vec::new();
    request
        .parse_u16(reply, &mut values)
        .map_err(|error| reply_error(error, reply))?;
    for (bytes, value) in data.as_chunks_mut::<2>().0.iter_mut().zip(values) {
        *bytes = value.to_be_bytes();
    }
    Ok(())
}

/// Function 06 for one register, 0x10 for several.
fn write_request(request: &mut ModbusRequest, register: u16, data: &[u8]) -> Vec<u8> {
    let mut frame = Vec::new();
    let built = match *data {
        [high, low] => {
            request.generate_set_holding(register, u16::from_be_bytes([high, low]), &mut frame)
        }
        _ => request.generate_set_holdings_bulk_from_slice(register, data, &mut frame),
    };
    built.expect("a Vec has room for any frame");
    frame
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
        let mut request = self.request();
        let frame = write_request(&mut request, register, data);
        // Address, function, 4 bytes, CRC: 06 and 0x10 alike.
        let reply = self.transact(&frame, 8, write_processing_max(register))?;
        request
            .parse_ok(&reply)
            .map_err(|error| reply_error(error, &reply))?;
        // rmodbus checks the CRC, address and function, not the echo.
        if !echoes(&frame, &reply) {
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
        let mut request = self.request();
        let mut frame = Vec::new();
        request
            .generate_get_holdings(register, (data.len() / 2) as u16, &mut frame)
            .expect("a Vec has room for any frame");
        // Address, function, byte count, the data, CRC.
        let reply = self.transact(&frame, 5 + data.len(), PROCESSING_MAX)?;
        read_words(&request, &reply, data)
    }
}

impl UnansweredWrite for Rtu {
    fn write_unanswered(&mut self, register: u16, data: &[u8]) -> Result<(), Error> {
        let frame = write_request(&mut self.request(), register, data);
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

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(data: &[u8], register: u16) -> Vec<u8> {
        write_request(&mut ModbusRequest::new(1, ModbusProto::Rtu), register, data)
    }

    #[test]
    fn one_register_is_function_06() {
        // FA00 = C000: run forward, as `start` sends it.
        assert_eq!(
            frame(&[0xC0, 0x00], 0xFA00),
            [0x01, 0x06, 0xFA, 0x00, 0xC0, 0x00, 0xE9, 0x12]
        );
    }

    /// A reply of address 1, function 03, `data` with its byte count, CRC.
    fn read_reply(data: &[u8]) -> Vec<u8> {
        let mut reply = vec![0x01, 0x03, data.len() as u8];
        reply.extend_from_slice(data);
        let mut crc: u16 = 0xFFFF;
        for &byte in &reply {
            crc ^= u16::from(byte);
            for _ in 0..8 {
                crc = if crc & 1 == 1 {
                    (crc >> 1) ^ 0xA001
                } else {
                    crc >> 1
                };
            }
        }
        reply.extend_from_slice(&crc.to_le_bytes());
        reply
    }

    /// A read of FD00 and FD01 against `reply`.
    fn read_two(reply: &[u8]) -> Result<[u8; 4], Error> {
        let mut request = ModbusRequest::new(1, ModbusProto::Rtu);
        request
            .generate_get_holdings(0xFD00, 2, &mut Vec::new())
            .unwrap();
        let mut data = [0u8; 4];
        read_words(&request, reply, &mut data).map(|()| data)
    }

    #[test]
    fn a_read_reply_must_have_exactly_the_words_asked_for() {
        assert_eq!(
            read_two(&read_reply(&[0x13, 0x88, 0x04, 0x00])).unwrap(),
            [0x13, 0x88, 0x04, 0x00]
        );
        for data in [&[][..], &[0x13, 0x88], &[0x13, 0x88, 0x04, 0x00, 0, 0]] {
            assert!(matches!(
                read_two(&read_reply(data)),
                Err(Error::InvalidReply)
            ));
        }
    }

    #[test]
    fn a_write_reply_must_echo_the_request() {
        let single = frame(&[0xC0, 0x00], 0xFA00);
        assert!(echoes(&single, &single));
        assert!(!echoes(
            &single,
            &[0x01, 0x06, 0xFA, 0x00, 0xC4, 0x00, 0, 0]
        ));
        let block = frame(&[0xC4, 0x00, 0x09, 0xC4], 0x1870);
        assert!(echoes(&block, &[0x01, 0x10, 0x18, 0x70, 0x00, 0x02, 0, 0]));
        assert!(!echoes(&block, &[0x01, 0x10, 0x18, 0x71, 0x00, 0x02, 0, 0]));
    }

    #[test]
    fn several_registers_are_function_10() {
        assert_eq!(
            frame(&[0xC4, 0x00, 0x09, 0xC4], 0x1870),
            [
                0x01, 0x10, 0x18, 0x70, 0x00, 0x02, 0x04, 0xC4, 0x00, 0x09, 0xC4, 0x64, 0x78
            ]
        );
    }
}
