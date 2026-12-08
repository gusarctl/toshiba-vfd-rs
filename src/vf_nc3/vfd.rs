//! `Vfd`: the usual operations on one VF-nC3, on top of its register map.
//! The same operations come blocking (`blocking`) and async (`asynch`).

use super::StatusFields;
use super::parameters::FrequencyMode;
use crate::{Current, Frequency, Percent, Voltage};

/// The output frequency and status 1, read together.
#[derive(Clone, Copy, Debug)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct Report {
    pub frequency: Frequency,
    pub status: StatusFields,
}

/// FD00–FD05, or FE00–FE05 as they were at the last trip.
#[derive(Clone, Copy, Debug)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct Monitor {
    pub output_frequency: Frequency,
    pub status: StatusFields,
    pub frequency_setpoint: Frequency,
    /// % of the drive's rated current.
    pub output_current: Percent,
    /// DC bus, % of the rated voltage.
    pub input_voltage: Percent,
    /// % of the rated voltage.
    pub output_voltage: Percent,
}

/// The drive's rated current and voltage (FE70, FE71): what the monitor's
/// percentages are of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct Rating {
    pub current: Current,
    pub voltage: Voltage,
}

/// FD23 and FD24: how close the motor (OL2) and the drive (OL1) are to
/// an overload trip, which comes at 100 %.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct Overload {
    pub motor: Percent,
    pub inverter: Percent,
}

/// FD46: where the frequency comes from now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
#[non_exhaustive]
pub enum ActiveFrequency {
    Mode(FrequencyMode),
    /// Preset speeds take priority over any mode.
    PresetSpeed,
}

impl ActiveFrequency {
    fn from_code(code: u16) -> Option<Self> {
        match code {
            255 => Some(ActiveFrequency::PresetSpeed),
            code => FrequencyMode::from_u16(code).map(ActiveFrequency::Mode),
        }
    }
}

/// The Modbus address every drive on the bus takes a write to, none of
/// them replying: `Vfd::send_unanswered` over a transport aimed at it.
pub const BROADCAST_ADDRESS: u8 = 0;

/// FB07 of a VF-nC3.
pub const SERIES_TYPE: u16 = 208;

/// How long after `Vfd::reset_fault` the status still shows the old trip.
/// Not from the manual: 100 ms has been enough on the bench.
pub const RESET_SETTLE: core::time::Duration = core::time::Duration::from_millis(100);

duplicate::duplicate! {
    [
    module      async_    maybe_await(e)  Interface                  Unanswered              Raw                  read_op        write_op        execute_op        block_on(e);
    [blocking]  []        [e]             [RegisterInterface]        [UnansweredWrite]       [RawFunction]        [read]         [write]         [execute]         [e];
    [asynch]    [async]   [e.await]       [AsyncRegisterInterface]   [AsyncUnansweredWrite]  [AsyncRawFunction]   [read_async]   [write_async]   [execute_async]   [crate::test_support::now(e)];
    ]
pub mod module {
    use super::super::block;
    use super::super::commands;
    use super::super::identification::{self, Identification};
    use super::super::parameters::{CommandMode, Setting};
    use super::super::{
        Alarm2Fields, AlarmFields, Capacity, CommandFields, InputTerminalsFields,
        OutputTerminalsFields, PartLifeFields, Status2Fields, Status3Fields, TripCode, VfNc3,
    };
    use super::{ActiveFrequency, Monitor, Overload, Rating, Report};
    use crate::device_driver::{Block, Fieldset, FieldsetMetadata, Interface, RegisterInterfaceBase};
    use crate::{Direction, Frequency, Power, Raw, ReplyError, SignedPercent, Unanswered};

    type Error<I> = <I as RegisterInterfaceBase>::Error;

    /// One drive. Every operation is one Modbus transaction unless it
    /// says otherwise.
    ///
    /// `Ok` means the drive answered. An `Err` does not mean the drive
    /// didn't act: if the reply was lost, the command may well have run.
    /// What to do then (stop it again, stop polling it) is up to the
    /// caller.
    pub struct Vfd<I> {
        registers: VfNc3<I>,
    }

    impl<I> Vfd<I>
    where
        I: Interface<AddressType = u16>,
    {
        pub fn new(interface: I) -> Self {
            Self {
                registers: VfNc3::new(interface),
            }
        }

        /// The register map, for anything the operations here don't cover,
        /// parameters included (writing one stores it in EEPROM, see
        /// `parameters`).
        pub fn registers(&mut self) -> &mut VfNc3<I> {
            &mut self.registers
        }

        /// The transport back, e.g. to close its port or hand it to
        /// another drive's `Vfd`.
        pub fn into_inner(self) -> I {
            self.registers.free()
        }

        /// Run in `direction` at `frequency`: command and frequency in one
        /// block write (function 0x10 to 0x1870/0x1871). Needs exactly the
        /// drive's F870 = 1 and F871 = 3, which take effect after a power
        /// cycle. The drive answers exception 04 only when they are 0 or
        /// it is busy; a wrong non-zero pair goes undetected, the two words
        /// written to whatever registers it selects (RS485 manual, 5.1.5).
        /// Supported with CMOD = 2 and FMOD = 3, what the `setup` example
        /// writes.
        ///
        /// The command word also carries command and frequency priority,
        /// with which, by the manuals, CMOD and FMOD don't matter (see
        /// `commands`). Unchecked on a drive, the frequency in the block
        /// write in particular: with FMOD elsewhere the motor might run at
        /// FMOD's frequency instead. CMOD and FMOD also bound the
        /// communication time-out: the manuals word F808 = 1 and 2 as
        /// "CMOD or FMOD selects RS485" (unchecked on a drive whether
        /// FA00's priority alone counts).
        pub async_ fn start(
            &mut self,
            direction: Direction,
            frequency: Frequency,
        ) -> Result<(), Error<I>> {
            maybe_await([self.registers
                .bulk_write()
                .with(|d| d.block_command().plan())
                .with(|d| d.block_frequency().plan())
                .execute_op(|(command, block_frequency)| {
                    *command = commands::run(direction);
                    block_frequency.set_frequency(frequency);
                })])
        }

        /// FA01 alone: the frequency. The drive follows it with FMOD = 3;
        /// by the manuals also while FA00's frequency priority is set: by
        /// a `commands` word with frequency priority since the last power
        /// cycle, reset, or word without it (unchecked on a drive).
        pub async_ fn set_frequency(&mut self, frequency: Frequency) -> Result<(), Error<I>> {
            maybe_await([self.registers
                .frequency_command()
                .write_op(|fields| fields.set_frequency(frequency))])
        }

        /// Write FA00: any command word, `commands` has the usual ones.
        /// Bits 14 and 15 are frequency and command priority; a word
        /// without them ends the priority the `commands` words set (see
        /// `commands`).
        pub async_ fn command(&mut self, command: CommandFields) -> Result<(), Error<I>> {
            maybe_await([self.registers
                .command()
                .write_op(|fields| *fields = command)])
        }

        pub async_ fn coast_to_stop(&mut self) -> Result<(), Error<I>> {
            maybe_await([self.command(commands::coast_to_stop())])
        }

        /// Stop along the deceleration ramp: no trip latched, no reset
        /// needed.
        pub async_ fn decelerate_to_stop(&mut self) -> Result<(), Error<I>> {
            maybe_await([self.command(commands::decelerate_to_stop())])
        }

        /// Trip the drive over RS485. The drive reports an `E` trip;
        /// use `reset_fault` to clear it before running again.
        /// `Ok` confirms the write reply. Read the drive status to check
        /// whether the trip is active.
        pub async_ fn emergency_stop(&mut self) -> Result<(), Error<I>> {
            maybe_await([self.command(commands::emergency_stop())])
        }

        /// Stop along the ramp, forced DC braking pulsed on and straight
        /// back off, in two transactions. Releasing the bit starts the
        /// F252-timed braking the drive ends by itself; held, it would
        /// brake indefinitely (`commands::dc_brake_to_stop`).
        ///
        /// The release is sent whatever became of the first write: a
        /// write whose reply was lost may well have set the bit. `Ok`
        /// only when both were answered; otherwise the first error, and
        /// the bit may still be set. Send `decelerate_to_stop` until it is
        /// answered; that releases it.
        ///
        /// Not cancel-safe: dropping the future between the two writes
        /// leaves the bit set, with the same remedy.
        pub async_ fn dc_brake_to_stop(&mut self) -> Result<(), Error<I>> {
            let brake = maybe_await([self.command(commands::dc_brake_to_stop())]);
            let release = maybe_await([self.command(commands::decelerate_to_stop())]);
            brake.and(release)
        }

        pub async_ fn output_frequency(&mut self) -> Result<Frequency, Error<I>> {
            Ok(maybe_await([self.registers.output_frequency().read_op()])?.frequency())
        }

        /// FD00 and FD01 in one read.
        pub async_ fn read_status(&mut self) -> Result<Report, Error<I>> {
            let (output, status) = maybe_await([self
                .registers
                .bulk_read()
                .with(|d| d.output_frequency().plan())
                .with(|d| d.status().plan())
                .execute_op()])?;
            Ok(Report {
                frequency: output.frequency(),
                status,
            })
        }

        /// FC90: the current trip; `TripCode::NoError` without one.
        pub async_ fn trip_code(&mut self) -> Result<TripCode, Error<I>> {
            Ok(maybe_await([self.registers.trip_code().read_op()])?.code())
        }

        /// FC91: the warnings issued.
        pub async_ fn alarms(&mut self) -> Result<AlarmFields, Error<I>> {
            maybe_await([self.registers.alarm().read_op()])
        }

        /// FC92: the second set of warnings.
        pub async_ fn alarms2(&mut self) -> Result<Alarm2Fields, Error<I>> {
            maybe_await([self.registers.alarm_2().read_op()])
        }

        /// FD00–FD05 in one read.
        pub async_ fn read_monitor(&mut self) -> Result<Monitor, Error<I>> {
            let (output_frequency, status, setpoint, current, input, output) = maybe_await([self
                .registers
                .bulk_read()
                .with(|d| d.output_frequency().plan())
                .with(|d| d.status().plan())
                .with(|d| d.frequency_setpoint().plan())
                .with(|d| d.output_current().plan())
                .with(|d| d.input_voltage().plan())
                .with(|d| d.output_voltage().plan())
                .execute_op()])?;
            Ok(Monitor {
                output_frequency: output_frequency.frequency(),
                status,
                frequency_setpoint: setpoint.frequency(),
                output_current: current.percent(),
                input_voltage: input.percent(),
                output_voltage: output.percent(),
            })
        }

        /// FE00–FE05 in one read: the monitor as it was at the last trip.
        /// The drive keeps it after a fault reset.
        pub async_ fn read_trip_monitor(&mut self) -> Result<Monitor, Error<I>> {
            let (output_frequency, status, setpoint, current, input, output) = maybe_await([self
                .registers
                .bulk_read()
                .with(|d| d.trip_output_frequency().plan())
                .with(|d| d.trip_status().plan())
                .with(|d| d.trip_frequency_setpoint().plan())
                .with(|d| d.trip_output_current().plan())
                .with(|d| d.trip_input_voltage().plan())
                .with(|d| d.trip_output_voltage().plan())
                .execute_op()])?;
            Ok(Monitor {
                output_frequency: output_frequency.frequency(),
                status,
                frequency_setpoint: setpoint.frequency(),
                output_current: current.percent(),
                input_voltage: input.percent(),
                output_voltage: output.percent(),
            })
        }

        /// FE10–FE13 in one read: the last four trip codes, latest first.
        pub async_ fn past_trips(&mut self) -> Result<[TripCode; 4], Error<I>> {
            let (first, second, third, fourth) = maybe_await([self
                .registers
                .bulk_read()
                .with(|d| d.past_trip_1().plan())
                .with(|d| d.past_trip_2().plan())
                .with(|d| d.past_trip_3().plan())
                .with(|d| d.past_trip_4().plan())
                .execute_op()])?;
            Ok([first.code(), second.code(), third.code(), fourth.code()])
        }

        /// FD42.
        pub async_ fn status2(&mut self) -> Result<Status2Fields, Error<I>> {
            maybe_await([self.registers.status_2().read_op()])
        }

        /// FD49: accelerating, decelerating, at constant speed, ramp
        /// completed.
        pub async_ fn status3(&mut self) -> Result<Status3Fields, Error<I>> {
            maybe_await([self.registers.status_3().read_op()])
        }

        /// FE49: `status3` as it was at the last trip.
        pub async_ fn trip_status3(&mut self) -> Result<Status3Fields, Error<I>> {
            maybe_await([self.registers.trip_status_3().read_op()])
        }

        /// FE70 and FE71 in one read.
        pub async_ fn rating(&mut self) -> Result<Rating, Error<I>> {
            let (current, voltage) = maybe_await([self
                .registers
                .bulk_read()
                .with(|d| d.rated_current().plan())
                .with(|d| d.rated_voltage().plan())
                .execute_op()])?;
            Ok(Rating {
                current: current.current(),
                voltage: voltage.voltage(),
            })
        }

        /// FE14.
        pub async_ fn operation_hours(&mut self) -> Result<u16, Error<I>> {
            Ok(maybe_await([self.registers.operation_hours().read_op()])?.hours())
        }

        /// FE80.
        pub async_ fn power_on_hours(&mut self) -> Result<u16, Error<I>> {
            Ok(maybe_await([self.registers.power_on_hours().read_op()])?.hours())
        }

        /// FE79.
        pub async_ fn part_life(&mut self) -> Result<PartLifeFields, Error<I>> {
            maybe_await([self.registers.part_life().read_op()])
        }

        /// FD06 and FD07 in one read.
        pub async_ fn terminals(
            &mut self,
        ) -> Result<(InputTerminalsFields, OutputTerminalsFields), Error<I>> {
            maybe_await([self
                .registers
                .bulk_read()
                .with(|d| d.input_terminals().plan())
                .with(|d| d.output_terminals().plan())
                .execute_op()])
        }

        /// FD16.
        pub async_ fn estimated_speed(&mut self) -> Result<Frequency, Error<I>> {
            Ok(maybe_await([self.registers.estimated_speed().read_op()])?.frequency())
        }

        /// FD18 in % of the motor's rated torque, read as signed: negative
        /// presumably while regenerating (the manual doesn't say the
        /// register is signed).
        pub async_ fn torque(&mut self) -> Result<SignedPercent, Error<I>> {
            Ok(maybe_await([self.registers.torque().read_op()])?.percent())
        }

        /// FD23 and FD24 in one read.
        pub async_ fn overload(&mut self) -> Result<Overload, Error<I>> {
            let (motor, inverter) = maybe_await([self
                .registers
                .bulk_read()
                .with(|d| d.motor_overload().plan())
                .with(|d| d.inverter_overload().plan())
                .execute_op()])?;
            Ok(Overload {
                motor: motor.percent(),
                inverter: inverter.percent(),
            })
        }

        /// FD30.
        pub async_ fn output_power(&mut self) -> Result<Power, Error<I>> {
            Ok(maybe_await([self.registers.output_power().read_op()])?.power())
        }

        /// FD45: where run commands come from now; `None` for a value the
        /// manual doesn't list.
        pub async_ fn command_source(&mut self) -> Result<Option<CommandMode>, Error<I>> {
            let code = maybe_await([self.registers.command_source().read_op()])?.code();
            Ok(CommandMode::from_u16(code))
        }

        /// FD46: where the frequency comes from now; `None` for a value
        /// the manual doesn't list.
        pub async_ fn frequency_source(
            &mut self,
        ) -> Result<Option<ActiveFrequency>, Error<I>> {
            let code = maybe_await([self.registers.frequency_source().read_op()])?.code();
            Ok(ActiveFrequency::from_code(code))
        }

        /// FB05: which VF-nC3 this is; `None` for a code the manual
        /// doesn't list.
        pub async_ fn capacity(&mut self) -> Result<Option<Capacity>, Error<I>> {
            let code = maybe_await([self.registers.capacity_code().read_op()])?.code();
            Ok(Capacity::from_code(code))
        }

        /// FE08 and FE73: the application and motor CPUs' firmware
        /// versions. Two transactions.
        pub async_ fn cpu_versions(&mut self) -> Result<(u16, u16), Error<I>> {
            let application = maybe_await([self.registers.cpu_version_1().read_op()])?.version();
            let motor = maybe_await([self.registers.cpu_version_2().read_op()])?.version();
            Ok((application, motor))
        }

        /// FB07: `SERIES_TYPE` when the drive is a VF-nC3.
        pub async_ fn series_type(&mut self) -> Result<u16, Error<I>> {
            Ok(maybe_await([self.registers.series_type().read_op()])?.code())
        }

        /// A parameter by its communication number, in its communication
        /// unit. `registers()` has each parameter typed.
        pub async_ fn read_parameter(&mut self, number: u16) -> Result<u16, Error<I>> {
            let mut data = [0u8; 2];
            maybe_await([self.registers.interface().read_register(
                number,
                &mut data,
                &FieldsetMetadata::DEFAULT,
            )])?;
            Ok(u16::from_be_bytes(data))
        }

        /// Write `setting` to the drive's RAM and EEPROM, which lasts about
        /// 10,000 writes per parameter: for provisioning, not at run time. Most
        /// parameters take effect only after the drive's reset.
        pub async_ fn write_setting(&mut self, setting: Setting) -> Result<(), Error<I>> {
            let mut data = setting.value().to_be_bytes();
            maybe_await([self.registers.interface().write_register(
                setting.register(),
                &mut data,
                &FieldsetMetadata::DEFAULT,
            )])
        }

        /// Whether the drive holds `setting` now.
        pub async_ fn holds(&mut self, setting: Setting) -> Result<bool, Error<I>> {
            Ok(maybe_await([self.read_parameter(setting.register())])? == setting.value())
        }
    }

    impl<I> Vfd<I>
    where
        I: Interface<AddressType = u16> + Unanswered,
    {
        /// Clear a trip. The drive doesn't reply, so this returns once the
        /// write is sent; wait `RESET_SETTLE` before reading its status.
        pub async_ fn reset_fault(&mut self) -> Result<(), Error<I>> {
            maybe_await([self.send_unanswered(commands::reset_fault())])
        }

        /// Write FA00 without waiting for a reply: the fault reset, or
        /// any command to `BROADCAST_ADDRESS`, where no drive replies.
        pub async_ fn send_unanswered(&mut self, mut command: CommandFields) -> Result<(), Error<I>> {
            let address = self.registers.command().address();
            maybe_await([self.registers
                .interface()
                .write_unanswered(address, command.as_slice_mut())])
        }
    }

    impl<I> Vfd<I>
    where
        I: Interface<AddressType = u16> + Raw,
    {
        /// Identification (0x2B): manufacturer, model, firmware version.
        pub async_ fn identification(&mut self) -> Result<Identification, ReplyError<Error<I>>> {
            let mut reply = [0u8; identification::REPLY_MAX];
            let length = maybe_await([self.registers.interface().raw_function(
                identification::FUNCTION,
                &identification::REQUEST,
                &mut reply,
            )])?;
            Identification::parse(&reply[..length]).ok_or(ReplyError::Malformed)
        }

        /// Block write and read (0x17): `command` and `frequency` into
        /// FA00/FA01 through block write data 1–2, and `N` (2–5) words
        /// back (the ones F875–F879 select), in one transaction. Needs the
        /// drive's F870 = 1 and F871 = 3, as `start`.
        pub async_ fn exchange<const N: usize>(
            &mut self,
            command: CommandFields,
            frequency: Frequency,
        ) -> Result<[u16; N], ReplyError<Error<I>>> {
            const { assert!(N >= 2 && N <= 5, "the drive reads back 2–5 words") };
            let request = block::request(N, command, frequency);
            let mut reply = [0u8; 11];
            let length = maybe_await([self.registers.interface().raw_function(
                block::FUNCTION,
                &request,
                &mut reply,
            )])?;
            block::parse(&reply[..length]).ok_or(ReplyError::Malformed)
        }
    }

    #[cfg(test)]
    mod tests {
        extern crate std;

        use super::*;
        use super::super::super::parameters;
        use crate::test_support::{Recorder, Transaction};
        use crate::{Current, Percent, Voltage};
        use std::vec::Vec;

        fn vfd(reply: &[u8]) -> Vfd<Recorder> {
            Vfd::new(Recorder::replying(reply))
        }

        fn transactions(vfd: &mut Vfd<Recorder>) -> Vec<Transaction> {
            core::mem::take(&mut vfd.registers().interface().transactions)
        }

        #[test]
        fn each_operation_is_the_transactions_the_firmware_always_made() {
            let mut vfd = vfd(&[]);
            let thirty = Frequency::from_hz(30).unwrap();

            block_on([vfd.start(Direction::Reverse, thirty)]).unwrap();
            assert_eq!(
                transactions(&mut vfd),
                [("write", 0x1870, std::vec![0xC6, 0x00, 0x0B, 0xB8])]
            );

            block_on([vfd.coast_to_stop()]).unwrap();
            block_on([vfd.decelerate_to_stop()]).unwrap();
            assert_eq!(
                transactions(&mut vfd),
                [
                    ("write", 0xFA00, std::vec![0xC8, 0x00]),
                    ("write", 0xFA00, std::vec![0xC0, 0x00]),
                ]
            );

            block_on([vfd.dc_brake_to_stop()]).unwrap();
            assert_eq!(
                transactions(&mut vfd),
                [
                    ("write", 0xFA00, std::vec![0xC0, 0x80]),
                    ("write", 0xFA00, std::vec![0xC0, 0x00]),
                ]
            );

            block_on([vfd.reset_fault()]).unwrap();
            assert_eq!(
                transactions(&mut vfd),
                [("unanswered", 0xFA00, std::vec![0xE0, 0x00])]
            );
        }

        #[test]
        fn emergency_stop_is_one_acknowledged_write() {
            let mut vfd = vfd(&[]);
            block_on([vfd.emergency_stop()]).unwrap();
            assert_eq!(
                transactions(&mut vfd),
                [("write", 0xFA00, std::vec![0x90, 0x00])]
            );
        }

        /// The release goes out whichever write fails, and the first
        /// error is the one returned.
        #[test]
        fn dc_braking_is_always_released() {
            let brake = ("write", 0xFA00, std::vec![0xC0, 0x80]);
            let release = ("write", 0xFA00, std::vec![0xC0, 0x00]);
            for failing in [&[0][..], &[1], &[0, 1]] {
                let mut vfd = Vfd::new(Recorder::failing(failing));
                assert_eq!(block_on([vfd.dc_brake_to_stop()]), Err(()));
                assert_eq!(transactions(&mut vfd), [brake.clone(), release.clone()]);
            }
        }

        #[test]
        fn a_transport_error_is_returned_as_is() {
            let mut vfd = Vfd::new(Recorder::failing(&[0]));
            assert_eq!(block_on([vfd.read_status()]).map(|_| ()), Err(()));
            let mut vfd = Vfd::new(Recorder::failing(&[0]));
            assert_eq!(
                block_on([vfd.identification()]),
                Err(ReplyError::Transport(()))
            );
            let mut vfd = Vfd::new(Recorder::failing(&[0]));
            let words: Result<[u16; 2], _> =
                block_on([vfd.exchange(commands::decelerate_to_stop(), Frequency::ZERO)]);
            assert_eq!(words, Err(ReplyError::Transport(())));
        }

        #[test]
        fn into_inner_gives_the_transport_back() {
            let mut vfd = vfd(&[]);
            block_on([vfd.decelerate_to_stop()]).unwrap();
            let recorder = vfd.into_inner();
            assert_eq!(
                recorder.transactions,
                [("write", 0xFA00, std::vec![0xC0, 0x00])]
            );
        }

        #[test]
        fn the_frequency_alone_is_fa01() {
            let mut vfd = vfd(&[]);
            block_on([vfd.set_frequency(Frequency::from_hz(50).unwrap())]).unwrap();
            assert_eq!(
                transactions(&mut vfd),
                [("write", 0xFA01, std::vec![0x13, 0x88])]
            );
        }

        #[test]
        fn the_status_is_one_read_of_frequency_and_status() {
            let mut vfd = vfd(&[0x0B, 0xB8, 0x00, 0x06]);
            let report = block_on([vfd.read_status()]).unwrap();
            assert_eq!(transactions(&mut vfd), [("read", 0xFD00, std::vec![0; 4])]);
            assert_eq!(report.frequency, Frequency::from_hz(30).unwrap());
            assert!(report.status.tripped());
            assert!(report.status.alarm());
            assert!(!report.status.running());
        }

        #[test]
        fn alarms_are_the_bits_of_fc91() {
            // Bits 0, 4, 10 and 15.
            let mut vfd = vfd(&[0x84, 0x11]);
            let alarms = block_on([vfd.alarms()]).unwrap();
            assert_eq!(transactions(&mut vfd), [("read", 0xFC91, std::vec![0; 2])]);
            assert!(alarms.overcurrent());
            assert!(alarms.overvoltage());
            assert!(alarms.operation_time());
            assert!(alarms.lower_limit_stop());
            assert!(!alarms.inverter_overload());
            assert!(!alarms.motor_overload());
            assert!(!alarms.overheat());
        }

        #[test]
        fn the_monitor_is_one_read_of_fd00_to_fd05() {
            let reply = [
                0x0B, 0xB8, // 30.00 Hz
                0x04, 0x00, // running
                0x13, 0x88, // 50.00 Hz set
                0x1F, 0x40, // 80.00 %
                0x27, 0x10, // 100.00 %
                0x17, 0x70, // 60.00 %
            ];
            let mut vfd = vfd(&reply);
            let monitor = block_on([vfd.read_monitor()]).unwrap();
            assert_eq!(transactions(&mut vfd), [("read", 0xFD00, std::vec![0; 12])]);
            assert_eq!(monitor.output_frequency, Frequency::from_hz(30).unwrap());
            assert!(monitor.status.running());
            assert_eq!(monitor.frequency_setpoint, Frequency::from_hz(50).unwrap());
            assert_eq!(monitor.output_current, Percent::from(8000));
            assert_eq!(monitor.input_voltage, Percent::from(10000));
            assert_eq!(monitor.output_voltage, Percent::from(6000));

            let mut vfd = self::vfd(&reply);
            block_on([vfd.read_trip_monitor()]).unwrap();
            assert_eq!(transactions(&mut vfd), [("read", 0xFE00, std::vec![0; 12])]);
        }

        #[test]
        fn past_trips_are_one_read_latest_first() {
            let mut vfd = vfd(&[0x00, 0x18, 0x00, 0x01, 0x00, 0x00, 0x00, 0x0D]);
            assert_eq!(
                block_on([vfd.past_trips()]).unwrap(),
                [
                    TripCode::CommunicationTimeout,
                    TripCode::OverCurrentAcceleration,
                    TripCode::NoError,
                    TripCode::InverterOverload,
                ]
            );
            assert_eq!(transactions(&mut vfd), [("read", 0xFE10, std::vec![0; 8])]);
        }

        #[test]
        fn single_reads_name_their_registers() {
            // FC92 bits 3 and 7; FB07 = 208.
            let mut vfd = vfd(&[0x00, 0x88]);
            let alarms = block_on([vfd.alarms2()]).unwrap();
            assert!(alarms.overtorque());
            assert!(alarms.output_frequency_upper_limit());
            assert!(!alarms.part_life());
            assert!(!alarms.overload_stall());
            assert_eq!(transactions(&mut vfd), [("read", 0xFC92, std::vec![0; 2])]);

            let mut vfd = self::vfd(&[0x00, 0xD0]);
            assert_eq!(block_on([vfd.series_type()]).unwrap(), super::super::SERIES_TYPE);
            assert_eq!(transactions(&mut vfd), [("read", 0xFB07, std::vec![0; 2])]);
        }

        #[test]
        fn status3_is_the_ramp_of_fd49() {
            // Accelerating, ramp not completed: bit 14.
            let mut vfd = vfd(&[0x40, 0x00]);
            let status = block_on([vfd.status3()]).unwrap();
            assert_eq!(transactions(&mut vfd), [("read", 0xFD49, std::vec![0; 2])]);
            assert!(status.accelerating());
            assert!(!status.ramp_completed());
            assert!(!status.constant_speed());
        }

        #[test]
        fn the_rating_is_one_read_of_fe70_and_fe71() {
            let mut vfd = vfd(&[0x00, 0x30, 0x08, 0x98]);
            let rating = block_on([vfd.rating()]).unwrap();
            assert_eq!(transactions(&mut vfd), [("read", 0xFE70, std::vec![0; 4])]);
            assert_eq!(
                rating,
                Rating {
                    current: Current::from(48),
                    voltage: Voltage::from(2200),
                }
            );
        }

        #[test]
        fn a_broadcast_stop_is_one_unanswered_write() {
            let mut vfd = vfd(&[]);
            block_on([vfd.send_unanswered(commands::decelerate_to_stop())]).unwrap();
            assert_eq!(
                transactions(&mut vfd),
                [("unanswered", 0xFA00, std::vec![0xC0, 0x00])]
            );
        }

        #[test]
        fn sources_name_cmod_and_fmod() {
            let mut vfd = vfd(&[0x00, 0x02]);
            assert_eq!(block_on([vfd.command_source()]).unwrap(), Some(CommandMode::Rs485));
            assert_eq!(transactions(&mut vfd), [("read", 0xFD45, std::vec![0; 2])]);

            let mut vfd = self::vfd(&[0x00, 0xFF]);
            assert_eq!(
                block_on([vfd.frequency_source()]).unwrap(),
                Some(ActiveFrequency::PresetSpeed)
            );
            assert_eq!(transactions(&mut vfd), [("read", 0xFD46, std::vec![0; 2])]);
        }

        #[test]
        fn torque_is_signed() {
            // -12.50 %
            let mut vfd = vfd(&[0xFB, 0x1E]);
            assert_eq!(u16::from(block_on([vfd.torque()]).unwrap()) as i16, -1250);
            assert_eq!(transactions(&mut vfd), [("read", 0xFD18, std::vec![0; 2])]);
        }

        #[test]
        fn overload_is_one_read_of_fd23_and_fd24() {
            let mut vfd = vfd(&[0x13, 0x88, 0x07, 0xD0]);
            assert_eq!(
                block_on([vfd.overload()]).unwrap(),
                Overload {
                    motor: Percent::from(5000),
                    inverter: Percent::from(2000),
                }
            );
            assert_eq!(transactions(&mut vfd), [("read", 0xFD23, std::vec![0; 4])]);
        }

        #[test]
        fn settings_are_written_and_read_by_communication_number() {
            let setting = parameters::inverter_number(3).unwrap();
            let mut vfd = vfd(&[0x00, 0x03]);
            block_on([vfd.write_setting(setting)]).unwrap();
            assert!(block_on([vfd.holds(setting)]).unwrap());
            assert_eq!(
                transactions(&mut vfd),
                [
                    ("write", 0x0802, std::vec![0x00, 0x03]),
                    ("read", 0x0802, std::vec![0; 2]),
                ]
            );
        }

        /// The manual's request (5.1.6): read 2 words from 0x1875, write
        /// 2 words (4 bytes) from 0x1870.
        #[test]
        fn the_block_exchange_is_the_manuals_frame() {
            let mut vfd = vfd(&[0x04, 0x0B, 0xB8, 0x04, 0x00]);
            let words: [u16; 2] = block_on([vfd.exchange(
                commands::run(Direction::Forward),
                Frequency::from_hz(30).unwrap(),
            )])
            .unwrap();
            assert_eq!(words, [0x0BB8, 0x0400]);
            assert_eq!(
                transactions(&mut vfd),
                [(
                    "raw",
                    0x17,
                    std::vec![
                        0x18, 0x75, 0x00, 0x02, 0x18, 0x70, 0x00, 0x02, 0x04, 0xC4, 0x00,
                        0x0B, 0xB8
                    ]
                )]
            );

            let mut short = self::vfd(&[0x04, 0x0B, 0xB8, 0x04]);
            let result: Result<[u16; 2], _> = block_on([short.exchange(
                commands::decelerate_to_stop(),
                Frequency::ZERO,
            )]);
            assert_eq!(result, Err(ReplyError::Malformed));
        }

        #[test]
        fn identification_reads_the_basic_objects() {
            let mut reply = std::vec![0x0E, 0x01, 0x01, 0x00, 0x00, 0x03, 0x00, 7];
            reply.extend_from_slice(b"TOSHIBA");
            reply.extend_from_slice(&[0x01, 11]);
            reply.extend_from_slice(b"VFnC3-2007P");
            reply.extend_from_slice(&[0x02, 4]);
            reply.extend_from_slice(b"0100");
            let mut vfd = vfd(&reply);
            let identification = block_on([vfd.identification()]).unwrap();
            assert_eq!(identification.model.as_str(), "VFnC3-2007P");
            assert_eq!(
                transactions(&mut vfd),
                [("raw", 0x2B, std::vec![0x0E, 0x01, 0x00])]
            );
        }

        /// A reply not as the manual's is `Malformed`, not a transport
        /// error: cut short, or with another MEI type.
        #[test]
        fn identification_rejects_a_malformed_reply() {
            let mut reply = std::vec![0x0E, 0x01, 0x01, 0x00, 0x00, 0x03, 0x00, 7];
            reply.extend_from_slice(b"TOSHIBA");
            let mut short = vfd(&reply);
            assert_eq!(
                block_on([short.identification()]),
                Err(ReplyError::Malformed)
            );
            // The whole valid reply, only the MEI type changed.
            reply.extend_from_slice(&[0x01, 11]);
            reply.extend_from_slice(b"VFnC3-2007P");
            reply.extend_from_slice(&[0x02, 4]);
            reply.extend_from_slice(b"0100");
            let mut valid = vfd(&reply);
            assert!(block_on([valid.identification()]).is_ok());
            reply[0] = 0x0D;
            let mut other_mei = vfd(&reply);
            assert_eq!(
                block_on([other_mei.identification()]),
                Err(ReplyError::Malformed)
            );
        }

        /// Five words, the most the drive reads back; the request asks for
        /// five.
        #[test]
        fn the_block_exchange_reads_five_words() {
            let mut vfd = vfd(&[
                0x0A, 0x0B, 0xB8, 0x04, 0x00, 0x00, 0x01, 0x00, 0x02, 0x00, 0x03,
            ]);
            let words: [u16; 5] = block_on([vfd.exchange(
                commands::run(Direction::Forward),
                Frequency::from_hz(30).unwrap(),
            )])
            .unwrap();
            assert_eq!(words, [0x0BB8, 0x0400, 0x0001, 0x0002, 0x0003]);
            let request = &transactions(&mut vfd)[0].2;
            assert_eq!(request[..4], [0x18, 0x75, 0x00, 0x05]);
        }

        /// The byte count must be the reply's length and the words asked
        /// for.
        #[test]
        fn the_block_exchange_rejects_a_byte_count_off_the_reply() {
            for reply in [
                &[0x06, 0x0B, 0xB8, 0x04, 0x00][..],
                &[0x04, 0x0B, 0xB8, 0x04, 0x00, 0x00, 0x01],
                &[0x06, 0x0B, 0xB8, 0x04, 0x00, 0x00, 0x01],
            ] {
                let mut vfd = vfd(reply);
                let result: Result<[u16; 2], _> = block_on([vfd.exchange(
                    commands::decelerate_to_stop(),
                    Frequency::ZERO,
                )]);
                assert_eq!(result, Err(ReplyError::Malformed), "{reply:02X?}");
            }
        }
    }
}
}
