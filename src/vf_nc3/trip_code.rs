/// Defines `TripCode` from one table of names and codes, so the conversions
/// both ways can't disagree.
macro_rules! trip_codes {
    ($($name:ident = $code:literal,)*) => {
        /// The trip codes of FC90 (and FE10–FE13), from the VF-nC3 manual's
        /// trip list. `NoError`: not tripped. `From<u16>` and `u16::from` are
        /// the register value; a code the list doesn't have is `Unknown`, so
        /// nothing is lost on the way to a log or a protocol.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        #[cfg_attr(feature = "defmt", derive(defmt::Format))]
        pub enum TripCode {
            $($name,)*
            /// A code the manual's list doesn't have. Only `From<u16>` makes
            /// one, never with a listed code. The instruction manual's trip
            /// table has two the RS485 manual's doesn't, auto-tuning errors
            /// ETN2 (0x55) and ETN3 (0x56): they come as `Unknown`.
            Unknown(u16),
        }

        impl TripCode {
            pub const fn from_code(code: u16) -> Self {
                match code {
                    $($code => Self::$name,)*
                    code => Self::Unknown(code),
                }
            }

            pub const fn code(self) -> u16 {
                match self {
                    $(Self::$name => $code,)*
                    Self::Unknown(code) => code,
                }
            }
        }
    };
}

trip_codes! {
    NoError = 0x00,
    OverCurrentAcceleration = 0x01,
    OverCurrentDeceleration = 0x02,
    OverCurrentConstantSpeed = 0x03,
    LoadOverCurrentAtStartup = 0x04,
    ArmOverCurrentAtStartup = 0x05,
    InputPhaseFailure = 0x08,
    OutputPhaseFailure = 0x09,
    OvervoltageAcceleration = 0x0a,
    OvervoltageDeceleration = 0x0b,
    OvervoltageConstantSpeed = 0x0c,
    InverterOverload = 0x0d,
    MotorOverload = 0x0e,
    BrakingResistorOverload = 0x0f,
    Overheat = 0x10,
    EmergencyStop = 0x11,
    EepromFault = 0x12,
    InitialReadError2 = 0x13,
    InitialReadError3 = 0x14,
    RamFault = 0x15,
    RomFault = 0x16,
    CpuFault = 0x17,
    CommunicationTimeout = 0x18,
    OutputCurrentDetectorError = 0x1a,
    OptionError = 0x1b,
    LowCurrent = 0x1d,
    MainCircuitUndervoltage = 0x1e,
    OverTorque = 0x20,
    GroundFault = 0x22,
    TuningError = 0x28,
    InverterTypeError = 0x29,
    AnalogInputOvervoltage = 0x2a,
    SpeedError = 0x2d,
    ExternalThermal = 0x2e,
    TerminalInputError = 0x32,
    Cpu2CommunicationError = 0x33,
    VfControlError = 0x34,
    Cpu2Fault = 0x35,
    Cpu3Fault = 0x3a,
    MainDeviceOverheat = 0x3e,
    ExternalPowerLogicCheckAlarm = 0x51,
    SourceLogicCheckAlarm = 0x52,
    SinkLogicCheckAlarm = 0x53,
    AutoTuningError = 0x54,
}

impl From<u16> for TripCode {
    fn from(code: u16) -> Self {
        Self::from_code(code)
    }
}

impl From<TripCode> for u16 {
    fn from(trip: TripCode) -> Self {
        trip.code()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_code_maps_back() {
        for code in 0..=u16::MAX {
            assert_eq!(TripCode::from_code(code).code(), code);
        }
        assert_eq!(TripCode::from_code(0x18), TripCode::CommunicationTimeout);
        assert_eq!(TripCode::from_code(0x06), TripCode::Unknown(0x06));
    }
}
