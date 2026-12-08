//! VF-nC3 parameters as `Setting`s: the communication number and the value
//! in the communication unit, from the manual's parameter list. A Modbus
//! write (function 0x06) stores a parameter in RAM and EEPROM, which
//! lasts about 10,000 writes per parameter, so these are for
//! provisioning, not for changing at run time. Most take effect only after the drive's reset.
//!
//! A builder whose value has a narrower range than its type returns
//! `None` outside it; in a `const`, `.unwrap()` makes that a compile
//! error.

use super::serial::{BaudRate, Parity};
use crate::Frequency;
use core::time::Duration;

/// One parameter write.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct Setting {
    register: u16,
    value: u16,
}

impl Setting {
    /// The parameter's communication number.
    pub const fn register(self) -> u16 {
        self.register
    }

    /// The value in the parameter's communication unit.
    pub const fn value(self) -> u16 {
        self.value
    }
}

const fn setting(register: u16, value: u16) -> Setting {
    Setting { register, value }
}

/// `time` in the parameters' unit, 0.1 s; `None` unless it is a whole
/// number of tenths within `max_tenths`.
const fn tenths(time: Duration, max_tenths: u16) -> Option<u16> {
    let millis = time.as_millis();
    if !millis.is_multiple_of(100) || !time.subsec_nanos().is_multiple_of(1_000_000) {
        return None;
    }
    let tenths = millis / 100;
    if tenths > max_tenths as u128 {
        return None;
    }
    Some(tenths as u16)
}

/// `setting(register, value)`, or `None` without a value.
const fn checked(register: u16, value: Option<u16>) -> Option<Setting> {
    match value {
        Some(value) => Some(setting(register, value)),
        None => None,
    }
}

/// CMOD: where run/stop commands come from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
#[non_exhaustive]
pub enum CommandMode {
    Terminals = 0,
    Panel = 1,
    Rs485 = 2,
}

impl CommandMode {
    pub const fn from_u16(value: u16) -> Option<Self> {
        Some(match value {
            0 => CommandMode::Terminals,
            1 => CommandMode::Panel,
            2 => CommandMode::Rs485,
            _ => return None,
        })
    }
}

/// FMOD: where the frequency command comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
#[non_exhaustive]
pub enum FrequencyMode {
    TerminalVi = 0,
    /// Setting dial, saved when its centre is pressed.
    Dial = 1,
    /// Setting dial, saved even through a power-off.
    DialSaved = 2,
    Rs485 = 3,
    UpDownInputs = 5,
}

impl FrequencyMode {
    pub const fn from_u16(value: u16) -> Option<Self> {
        Some(match value {
            0 => FrequencyMode::TerminalVi,
            1 => FrequencyMode::Dial,
            2 => FrequencyMode::DialSaved,
            3 => FrequencyMode::Rs485,
            5 => FrequencyMode::UpDownInputs,
            _ => return None,
        })
    }
}

/// F127: the input terminals' logic and supply.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum InputLogic {
    SinkInternalSupply = 0,
    Source = 100,
    SinkExternalSupply = 200,
}

/// F804: what a communication time-out (F803) does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum TimeoutAction {
    AlarmOnly = 0,
    TripCoastStop = 1,
    TripDecelerationStop = 2,
}

/// F808: when a communication time-out (F803) is detected.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum TimeoutCondition {
    Always = 0,
    /// While CMOD or FMOD selects RS485.
    WhileCommunicationSelected = 1,
    /// While CMOD or FMOD selects RS485 and the drive is running.
    WhileCommunicationSelectedAndRunning = 2,
}

/// F870, F871: what block write data 1 and 2 (0x1870, 0x1871) carry.
/// A new value takes effect after a power cycle or reset (RS485 manual,
/// 5.1.5).
///
/// The RS485 manual also lists 2, command 2 (FA20), which the
/// instruction manual leaves out; it isn't a variant here, as adding one
/// would break exhaustive matches. To set it, write 2 to 0x0870 or
/// 0x0871 through `Vfd::registers().interface()`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum BlockWriteData {
    None = 0,
    Command = 1,
    FrequencyCommand = 3,
    TerminalOutputs = 4,
    AnalogOutput = 5,
}

/// F875–F879: what block read data 1–5 carry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum BlockReadData {
    None = 0,
    Status = 1,
    OutputFrequency = 2,
    OutputCurrent = 3,
    OutputVoltage = 4,
    AlarmInformation = 5,
    PidFeedback = 6,
    InputTerminals = 7,
    OutputTerminals = 8,
    ViTerminal = 9,
}

/// One of the five block read slots, F875–F879.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum BlockReadSlot {
    First = 0,
    Second = 1,
    Third = 2,
    Fourth = 3,
    Fifth = 4,
}

/// One of the two block write slots, F870 and F871.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum BlockWriteSlot {
    First = 0,
    Second = 1,
}

/// F829: the protocol on the RS485 port.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum Protocol {
    Toshiba = 0,
    ModbusRtu = 1,
}

/// CMOD (0x0003).
#[must_use = "a setting does nothing until written, e.g. with `Vfd::write_setting`"]
pub const fn command_mode(mode: CommandMode) -> Setting {
    setting(0x0003, mode as u16)
}

/// FMOD (0x0004).
#[must_use = "a setting does nothing until written, e.g. with `Vfd::write_setting`"]
pub const fn frequency_mode(mode: FrequencyMode) -> Setting {
    setting(0x0004, mode as u16)
}

/// ACC (0x0009): acceleration time 1, 0.0–3000 s in 0.1 s.
#[must_use = "a setting does nothing until written, e.g. with `Vfd::write_setting`"]
pub const fn acceleration_time(time: Duration) -> Option<Setting> {
    checked(0x0009, tenths(time, 30000))
}

/// DEC (0x0010): deceleration time 1, 0.0–3000 s in 0.1 s.
#[must_use = "a setting does nothing until written, e.g. with `Vfd::write_setting`"]
pub const fn deceleration_time(time: Duration) -> Option<Setting> {
    checked(0x0010, tenths(time, 30000))
}

/// F127 (0x0127).
#[must_use = "a setting does nothing until written, e.g. with `Vfd::write_setting`"]
pub const fn input_logic(logic: InputLogic) -> Setting {
    setting(0x0127, logic as u16)
}

/// F250 (0x0250): DC braking starting frequency; 0 Hz: none.
#[must_use = "a setting does nothing until written, e.g. with `Vfd::write_setting`"]
pub const fn dc_braking_start_frequency(frequency: Frequency) -> Option<Setting> {
    // FH, the drive's maximum frequency, goes up to 400 Hz.
    if frequency.raw() > 40000 {
        return None;
    }
    Some(setting(0x0250, frequency.raw()))
}

/// F251 (0x0251): DC braking current, 0–100 %.
#[must_use = "a setting does nothing until written, e.g. with `Vfd::write_setting`"]
pub const fn dc_braking_current(percent: u8) -> Option<Setting> {
    if percent > 100 {
        return None;
    }
    Some(setting(0x0251, percent as u16))
}

/// F252 (0x0252): DC braking time, 0.0–25.5 s in 0.1 s.
#[must_use = "a setting does nothing until written, e.g. with `Vfd::write_setting`"]
pub const fn dc_braking_time(time: Duration) -> Option<Setting> {
    checked(0x0252, tenths(time, 255))
}

/// F300 (0x0300): PWM carrier frequency, 2.0–16.0 kHz, in 0.1 kHz.
#[must_use = "a setting does nothing until written, e.g. with `Vfd::write_setting`"]
pub const fn carrier_frequency_tenths_khz(tenths_khz: u16) -> Option<Setting> {
    if tenths_khz < 20 || tenths_khz > 160 {
        return None;
    }
    Some(setting(0x0300, tenths_khz))
}

/// F800 (0x0800). Takes effect after the drive's reset.
#[must_use = "a setting does nothing until written, e.g. with `Vfd::write_setting`"]
pub const fn baud_rate(rate: BaudRate) -> Setting {
    setting(0x0800, rate as u16)
}

/// F801 (0x0801). Takes effect after the drive's reset.
#[must_use = "a setting does nothing until written, e.g. with `Vfd::write_setting`"]
pub const fn parity(parity: Parity) -> Setting {
    setting(0x0801, parity as u16)
}

/// F802 (0x0802): the drive's address on the bus, 0–247. Takes effect at
/// once: the drive answers the write at its old address and the next
/// request at the new one.
#[must_use = "a setting does nothing until written, e.g. with `Vfd::write_setting`"]
pub const fn inverter_number(address: u8) -> Option<Setting> {
    if address > 247 {
        return None;
    }
    Some(setting(0x0802, address as u16))
}

/// F829 (0x0829). Takes effect after the drive's reset.
#[must_use = "a setting does nothing until written, e.g. with `Vfd::write_setting`"]
pub const fn protocol(protocol: Protocol) -> Setting {
    setting(0x0829, protocol as u16)
}

/// F880 (0x0880): a number of your own that the drive keeps, such as a
/// serial number or the drive's role in the machine. It doesn't affect
/// the drive.
#[must_use = "a setting does nothing until written, e.g. with `Vfd::write_setting`"]
pub const fn free_notes(value: u16) -> Setting {
    setting(0x0880, value)
}

/// F803 (0x0803): communication time-out, 0.1–100.0 s in 0.1 s; `None`:
/// disabled. `None` back for a time outside that or between tenths.
#[must_use = "a setting does nothing until written, e.g. with `Vfd::write_setting`"]
pub const fn communication_timeout(time: Option<Duration>) -> Option<Setting> {
    match time {
        Some(time) => match tenths(time, 1000) {
            // 0 disables the time-out: that is `None`.
            Some(0) | None => None,
            Some(tenths) => Some(setting(0x0803, tenths)),
        },
        None => Some(setting(0x0803, 0)),
    }
}

/// F805 (0x0805): how long the drive waits at least before replying,
/// 0.01–2.00 s in 0.01 s, for a master or a converter slow to turn the
/// line around; `None`: as fast as it can (the default). Needs CPU1
/// version 108 or later. `serial::Serial::response_time` assumes `None`.
#[must_use = "a setting does nothing until written, e.g. with `Vfd::write_setting`"]
pub const fn send_waiting_time(time: Option<Duration>) -> Option<Setting> {
    match time {
        Some(time) => {
            let millis = time.as_millis();
            if !millis.is_multiple_of(10) || !time.subsec_nanos().is_multiple_of(1_000_000) {
                return None;
            }
            let hundredths = millis / 10;
            // 0 is the default: that is `None`.
            if hundredths == 0 || hundredths > 200 {
                return None;
            }
            Some(setting(0x0805, hundredths as u16))
        }
        None => Some(setting(0x0805, 0)),
    }
}

/// F804 (0x0804).
#[must_use = "a setting does nothing until written, e.g. with `Vfd::write_setting`"]
pub const fn communication_timeout_action(action: TimeoutAction) -> Setting {
    setting(0x0804, action as u16)
}

/// F808 (0x0808).
#[must_use = "a setting does nothing until written, e.g. with `Vfd::write_setting`"]
pub const fn communication_timeout_condition(condition: TimeoutCondition) -> Setting {
    setting(0x0808, condition as u16)
}

/// F870, F871 (0x0870, 0x0871).
#[must_use = "a setting does nothing until written, e.g. with `Vfd::write_setting`"]
pub const fn block_write(slot: BlockWriteSlot, data: BlockWriteData) -> Setting {
    setting(0x0870 + slot as u16, data as u16)
}

/// F875–F879 (0x0875–0x0879).
#[must_use = "a setting does nothing until written, e.g. with `Vfd::write_setting`"]
pub const fn block_read(slot: BlockReadSlot, data: BlockReadData) -> Setting {
    setting(0x0875 + slot as u16, data as u16)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pair(setting: Setting) -> (u16, u16) {
        (setting.register(), setting.value())
    }

    #[test]
    fn send_waiting_time_is_in_hundredths() {
        assert_eq!(pair(send_waiting_time(None).unwrap()), (0x0805, 0));
        assert_eq!(
            pair(send_waiting_time(Some(Duration::from_millis(2000))).unwrap()),
            (0x0805, 200)
        );
    }

    /// Register numbers and values checked against VF-nC3s in service.
    #[test]
    fn settings_encode_to_known_register_writes() {
        assert_eq!(
            pair(input_logic(InputLogic::SinkInternalSupply)),
            (0x0127, 0)
        );
        assert_eq!(pair(command_mode(CommandMode::Rs485)), (0x0003, 2));
        assert_eq!(pair(frequency_mode(FrequencyMode::Rs485)), (0x0004, 3));
        assert_eq!(
            pair(carrier_frequency_tenths_khz(160).unwrap()),
            (0x0300, 160)
        );
        assert_eq!(
            pair(communication_timeout(Some(Duration::from_millis(2500))).unwrap()),
            (0x0803, 25)
        );
        assert_eq!(
            pair(communication_timeout_action(TimeoutAction::TripCoastStop)),
            (0x0804, 1)
        );
        assert_eq!(
            pair(communication_timeout_condition(
                TimeoutCondition::WhileCommunicationSelectedAndRunning
            )),
            (0x0808, 2)
        );
        assert_eq!(
            pair(block_write(BlockWriteSlot::First, BlockWriteData::Command)),
            (0x0870, 1)
        );
        assert_eq!(
            pair(block_write(
                BlockWriteSlot::Second,
                BlockWriteData::FrequencyCommand
            )),
            (0x0871, 3)
        );
        assert_eq!(
            pair(block_read(BlockReadSlot::First, BlockReadData::Status)),
            (0x0875, 1)
        );
        assert_eq!(
            pair(block_read(
                BlockReadSlot::Second,
                BlockReadData::OutputFrequency
            )),
            (0x0876, 2)
        );
        assert_eq!(
            pair(block_read(
                BlockReadSlot::Third,
                BlockReadData::OutputCurrent
            )),
            (0x0877, 3)
        );
        assert_eq!(
            pair(block_read(
                BlockReadSlot::Fourth,
                BlockReadData::OutputVoltage
            )),
            (0x0878, 4)
        );
        assert_eq!(
            pair(block_read(
                BlockReadSlot::Fifth,
                BlockReadData::AlarmInformation
            )),
            (0x0879, 5)
        );
        assert_eq!(
            pair(acceleration_time(Duration::from_secs(5)).unwrap()),
            (0x0009, 50)
        );
        assert_eq!(
            pair(deceleration_time(Duration::from_secs(5)).unwrap()),
            (0x0010, 50)
        );
        assert_eq!(
            pair(dc_braking_start_frequency(Frequency::ZERO).unwrap()),
            (0x0250, 0)
        );
        assert_eq!(pair(dc_braking_current(100).unwrap()), (0x0251, 100));
        assert_eq!(
            pair(dc_braking_time(Duration::from_secs(9)).unwrap()),
            (0x0252, 90)
        );
        assert_eq!(
            pair(acceleration_time(Duration::from_millis(500)).unwrap()),
            (0x0009, 5)
        );
        // A link as set up by hand on the drive's panel.
        assert_eq!(pair(baud_rate(BaudRate::Bps38400)), (0x0800, 5));
        assert_eq!(pair(parity(Parity::None)), (0x0801, 0));
        assert_eq!(pair(inverter_number(3).unwrap()), (0x0802, 3));
        assert_eq!(pair(protocol(Protocol::ModbusRtu)), (0x0829, 1));
        assert_eq!(pair(free_notes(1234)), (0x0880, 1234));
        assert_eq!(
            pair(deceleration_time(Duration::from_millis(500)).unwrap()),
            (0x0010, 5)
        );
    }

    #[test]
    fn values_out_of_range_give_none() {
        assert_eq!(acceleration_time(Duration::from_millis(550)), None);
        assert_eq!(acceleration_time(Duration::from_secs(3001)), None);
        assert_eq!(dc_braking_time(Duration::from_millis(25_600)), None);
        assert_eq!(dc_braking_current(101), None);
        assert_eq!(
            dc_braking_start_frequency(Frequency::from_hz(401).unwrap()),
            None
        );
        assert_eq!(carrier_frequency_tenths_khz(19), None);
        assert_eq!(carrier_frequency_tenths_khz(161), None);
        assert_eq!(inverter_number(248), None);
        assert_eq!(communication_timeout(Some(Duration::ZERO)), None);
        assert_eq!(
            communication_timeout(Some(Duration::from_millis(100_100))),
            None
        );
        assert_eq!(send_waiting_time(Some(Duration::ZERO)), None);
        assert_eq!(send_waiting_time(Some(Duration::from_millis(2010))), None);
        assert_eq!(send_waiting_time(Some(Duration::from_millis(15))), None);
    }

    /// In a `const`, `.unwrap()` checks the value at compile time.
    #[test]
    fn builders_work_in_a_const() {
        const PROFILE: [Setting; 2] = [
            acceleration_time(Duration::from_secs(5)).unwrap(),
            dc_braking_current(100).unwrap(),
        ];
        assert_eq!(pair(PROFILE[0]), (0x0009, 50));
    }
}
