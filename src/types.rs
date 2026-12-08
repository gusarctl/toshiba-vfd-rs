//! The values every TOSVERT model's registers share. Each register value
//! type wraps the register's own `u16`: `From<u16>` and `u16::from` are the
//! raw register value, the methods give it in whole units, and it prints
//! in its unit.

use core::fmt;

/// Which way the motor runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum Direction {
    Forward,
    Reverse,
}

/// The conversions to and from the register's `u16` (for `device-driver`'s
/// extern fields), and printing as the whole part and the remainder of the
/// raw value divided by `$divisor`, through the `$std` and `$defmt` formats.
macro_rules! register_value {
    ($name:ident, $divisor:literal, $std:literal, $defmt:literal) => {
        impl From<u16> for $name {
            fn from(raw: u16) -> Self {
                Self(raw)
            }
        }

        impl From<$name> for u16 {
            fn from(value: $name) -> Self {
                value.0
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, $std, self.0 / $divisor, self.0 % $divisor)
            }
        }

        impl fmt::Debug for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                fmt::Display::fmt(self, f)
            }
        }

        #[cfg(feature = "defmt")]
        impl defmt::Format for $name {
            fn format(&self, f: defmt::Formatter) {
                defmt::write!(f, $defmt, self.0 / $divisor, self.0 % $divisor)
            }
        }
    };
}

/// A frequency: centihertz (0.01 Hz) in a `u16`, so 655.35 Hz at most.
/// The drive itself goes no higher than its maximum frequency FH (30–400
/// Hz) and upper limit UL.
#[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Frequency(u16);

register_value!(Frequency, 100, "{}.{:02} Hz", "{=u16}.{=u16:02} Hz");

impl Frequency {
    pub const ZERO: Self = Self(0);

    /// `None` when `hz` doesn't fit the register (above 655 Hz).
    pub const fn from_hz(hz: u16) -> Option<Self> {
        match hz.checked_mul(100) {
            Some(centihertz) => Some(Self::from_centihertz(centihertz)),
            None => None,
        }
    }

    /// Construct a frequency in steps of 0.01 Hz. For example,
    /// `Frequency::from_centihertz(2550)` is 25.50 Hz.
    pub const fn from_centihertz(centihertz: u16) -> Self {
        Self(centihertz)
    }

    /// Whole hertz, the fraction dropped.
    pub const fn whole_hz(self) -> u16 {
        self.0 / 100
    }

    /// The register value, for the crate's `const fn`s, where `u16::from`
    /// can't run.
    pub(crate) const fn raw(self) -> u16 {
        self.0
    }
}

/// A share of a rated value (current, voltage, overload), in 0.01 %.
#[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Percent(u16);

register_value!(Percent, 100, "{}.{:02} %", "{=u16}.{=u16:02} %");

impl Percent {
    /// Whole percent, the fraction dropped.
    pub const fn whole_percent(self) -> u16 {
        self.0 / 100
    }
}

/// A share that can go negative, such as torque (presumably while
/// regenerating), in 0.01 % (the register's two's complement).
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub struct SignedPercent(u16);

impl SignedPercent {
    /// Whole percent, truncated toward zero.
    pub const fn whole_percent(self) -> i16 {
        self.hundredths() / 100
    }

    pub const fn is_negative(self) -> bool {
        self.hundredths() < 0
    }

    const fn hundredths(self) -> i16 {
        self.0 as i16
    }
}

impl From<u16> for SignedPercent {
    fn from(raw: u16) -> Self {
        Self(raw)
    }
}

impl From<SignedPercent> for u16 {
    fn from(value: SignedPercent) -> Self {
        value.0
    }
}

/// "-12.50 %".
impl fmt::Display for SignedPercent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let sign = if self.is_negative() { "-" } else { "" };
        let magnitude = self.hundredths().unsigned_abs();
        write!(f, "{sign}{}.{:02} %", magnitude / 100, magnitude % 100)
    }
}

impl fmt::Debug for SignedPercent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

#[cfg(feature = "defmt")]
impl defmt::Format for SignedPercent {
    fn format(&self, f: defmt::Formatter) {
        let sign = if self.is_negative() { "-" } else { "" };
        let magnitude = self.hundredths().unsigned_abs();
        defmt::write!(
            f,
            "{=str}{=u16}.{=u16:02} %",
            sign,
            magnitude / 100,
            magnitude % 100
        )
    }
}

/// Power in 0.01 kW.
#[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Power(u16);

register_value!(Power, 100, "{}.{:02} kW", "{=u16}.{=u16:02} kW");

impl Power {
    pub const fn watts(self) -> u32 {
        self.0 as u32 * 10
    }
}

/// A current in 0.1 A.
#[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Current(u16);

register_value!(Current, 10, "{}.{} A", "{=u16}.{=u16} A");

impl Current {
    pub const fn milliamps(self) -> u32 {
        self.0 as u32 * 100
    }
}

/// A voltage in 0.1 V.
#[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Voltage(u16);

register_value!(Voltage, 10, "{}.{} V", "{=u16}.{=u16} V");

impl Voltage {
    pub const fn millivolts(self) -> u32 {
        self.0 as u32 * 100
    }
}

#[cfg(test)]
mod tests {
    extern crate std;

    use super::*;
    use std::format;

    #[test]
    fn hertz_in_centihertz() {
        assert_eq!(u16::from(Frequency::from_hz(50).unwrap()), 5000);
        assert_eq!(u16::from(Frequency::from_hz(655).unwrap()), 65500);
        assert_eq!(Frequency::from_hz(656), None, "65600 doesn't fit a u16");
        assert_eq!(Frequency::from(5099).whole_hz(), 50);
    }

    #[test]
    fn values_print_in_their_units() {
        const FREQUENCY: Frequency = Frequency::from_centihertz(2550);
        assert_eq!(u16::from(FREQUENCY), 2550);
        assert_eq!(format!("{FREQUENCY}"), "25.50 Hz");
        assert_eq!(format!("{:?}", Frequency::from(5)), "0.05 Hz");
        assert_eq!(format!("{}", Percent::from(1250)), "12.50 %");
        assert_eq!(
            format!("{}", SignedPercent::from(-1250i16 as u16)),
            "-12.50 %"
        );
        assert_eq!(format!("{}", SignedPercent::from(-5i16 as u16)), "-0.05 %");
        assert_eq!(format!("{}", Power::from(150)), "1.50 kW");
        assert_eq!(format!("{}", Current::from(48)), "4.8 A");
        assert_eq!(format!("{}", Voltage::from(2200)), "220.0 V");
    }

    #[test]
    fn whole_units() {
        assert_eq!(Current::from(48).milliamps(), 4800);
        assert_eq!(Voltage::from(2200).millivolts(), 220_000);
        assert_eq!(Percent::from(1299).whole_percent(), 12);
        assert_eq!(SignedPercent::from(-1299i16 as u16).whole_percent(), -12);
        assert!(SignedPercent::from(-1i16 as u16).is_negative());
    }

    #[test]
    fn power_in_watts() {
        assert_eq!(Power::from(150).watts(), 1500);
        assert_eq!(Power::from(u16::MAX).watts(), 655_350);
    }
}
