# Changelog

## Unreleased (0.1.1)

- Added `commands::emergency_stop` and `Vfd::emergency_stop` for blocking
  and async transports. The drive reports an `E` trip, which can be
  cleared with `reset_fault`.
- Added `Frequency::from_centihertz` for fractional frequencies.
- Added `defmt::Format` for `vf_nc3::Report` and `vf_nc3::Monitor` when
  the `defmt` feature is enabled.

## 0.1.0

- Initial release of the Toshiba VF-nC3 driver with typed registers,
  blocking and async APIs, and Modbus RTU examples.
