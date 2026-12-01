/// The error code of a Modbus exception reply (function + 0x80) from a
/// VF-nC3 (manual, 5.3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
#[non_exhaustive]
pub enum Exception {
    /// 01: the function, or 0x2B's MEI type, isn't supported.
    Command,
    /// 02: no such communication number, or a write to a read-only one.
    CommunicationNumber,
    /// 03: the value is out of range, or 0x2B's device ID code is above 3.
    DataRange,
    /// 04: the write can't be done now: a parameter not writable while
    /// running, auto-tuning (TYP) in progress, F700 = 2 (RS485 writes
    /// inhibited) or F738 (password) set.
    UnableToExecute,
    /// A code the manual doesn't list.
    Unknown(u8),
}

impl Exception {
    pub const fn from_code(code: u8) -> Self {
        match code {
            1 => Exception::Command,
            2 => Exception::CommunicationNumber,
            3 => Exception::DataRange,
            4 => Exception::UnableToExecute,
            code => Exception::Unknown(code),
        }
    }
}
