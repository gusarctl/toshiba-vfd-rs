# Changelog

## Unreleased

### Documented

- Checked on a VF-nC3S-2007PL (firmware 0122): the block write and read
  (0x17) frame, identification (0x2B), F108 taking function numbers 7
  and 8, and F619 in 0.01 %. The register map no longer marks F108,
  F110 and F619 unchecked.

## 0.1.1 (2026-12-08)

### Added

- `commands::emergency_stop` and `Vfd::emergency_stop` for blocking
  and async transports. The drive reports an `E` trip, which can be
  cleared with `reset_fault`.
- `Frequency::from_centihertz` for fractional frequencies.
- `defmt::Format` for `vf_nc3::Report` and `vf_nc3::Monitor` when
  the `defmt` feature is enabled.
- `serial::Serial::reply_transmission`: the time of bytes the drive
  sends, two stop bits each.

### Fixed

- `serial::Serial::response_time` counted the drive's reply with one
  stop bit; the drive sends two (RS485 manual, 2), so the time came out
  short by up to a tenth of the reply.
- `serial::write_processing_max` gave a write to FA03 15 ms; FA03 goes to
  EEPROM, so it is 50 ms.
- The README example sends the stop straight after a start whose reply
  is lost.
- The example transports reject a write reply that doesn't echo the
  request. The `rmodbus` one checks a read reply's byte count before
  decoding it: rmodbus took a reply with extra words and panicked on one
  with none.
- The examples refuse the broadcast address 0 (and 248–255): a write to
  it reaches every drive on the bus and no reply comes.
- `serial run`, `serial reverse` and `rmodbus run` send a stop straight
  after a start whose reply is lost; a start that is answered leaves the
  drive running, as before.
- The `rmodbus` example sizes each time-out to the reply it waits for,
  not to a 255-byte one.

### Documented

- F870/F871 value 2 (command 2, FA20) and trip codes ETN2 (0x55) and
  ETN3 (0x56), which aren't variants yet: adding them would break
  exhaustive matches.
- Block write data 1 and 2 (0x1870, 0x1871) are only written together.
- Forced DC braking ignores F250 and F252, not F251.
- Negative parameter values are two's complement; FD18's sign is an
  assumption.

## 0.1.0

- Initial release of the Toshiba VF-nC3 driver with typed registers,
  blocking and async APIs, and Modbus RTU examples.
