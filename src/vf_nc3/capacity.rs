/// The supply a VF-nC3 is built for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
#[non_exhaustive]
pub enum Supply {
    /// Three-phase 200/240 V: VFnC3-2xxxP.
    ThreePhase200V,
    /// Single-phase 100/120 V: VFnC3S-1xxxP.
    SinglePhase100V,
    /// Single-phase 200/240 V: VFnC3S-2xxxPL.
    SinglePhase200V,
}

/// Which VF-nC3 a drive is, from its capacity code FB05 (manual,
/// Appendix 3). Only `from_code` makes one, so it is always a model the
/// manual lists.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Capacity {
    index: usize,
}

/// FB05 codes, the supply and power each stands for, the type form.
const MODELS: [(u16, Supply, u16, &str); 17] = [
    (0, Supply::ThreePhase200V, 100, "VFnC3-2001P"),
    (1, Supply::ThreePhase200V, 200, "VFnC3-2002P"),
    (2, Supply::ThreePhase200V, 400, "VFnC3-2004P"),
    (4, Supply::ThreePhase200V, 750, "VFnC3-2007P"),
    (6, Supply::ThreePhase200V, 1500, "VFnC3-2015P"),
    (7, Supply::ThreePhase200V, 2200, "VFnC3-2022P"),
    (9, Supply::ThreePhase200V, 3700, "VFnC3-2037P"),
    (12, Supply::SinglePhase100V, 100, "VFnC3S-1001P"),
    (13, Supply::SinglePhase100V, 200, "VFnC3S-1002P"),
    (14, Supply::SinglePhase100V, 400, "VFnC3S-1004P"),
    (15, Supply::SinglePhase100V, 750, "VFnC3S-1007P"),
    (24, Supply::SinglePhase200V, 100, "VFnC3S-2001PL"),
    (25, Supply::SinglePhase200V, 200, "VFnC3S-2002PL"),
    (26, Supply::SinglePhase200V, 400, "VFnC3S-2004PL"),
    (28, Supply::SinglePhase200V, 750, "VFnC3S-2007PL"),
    (30, Supply::SinglePhase200V, 1500, "VFnC3S-2015PL"),
    (31, Supply::SinglePhase200V, 2200, "VFnC3S-2022PL"),
];

impl Capacity {
    /// `None` for a code the manual doesn't list.
    pub const fn from_code(code: u16) -> Option<Self> {
        let mut index = 0;
        while index < MODELS.len() {
            if MODELS[index].0 == code {
                return Some(Capacity { index });
            }
            index += 1;
        }
        None
    }

    pub const fn supply(self) -> Supply {
        MODELS[self.index].1
    }

    /// The rated motor power.
    pub const fn watts(self) -> u16 {
        MODELS[self.index].2
    }

    /// FB05.
    pub const fn code(self) -> u16 {
        MODELS[self.index].0
    }

    /// The type form on the nameplate, e.g. "VFnC3S-1001P".
    pub const fn model(self) -> &'static str {
        MODELS[self.index].3
    }
}

impl core::fmt::Debug for Capacity {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(self.model())
    }
}

#[cfg(feature = "defmt")]
impl defmt::Format for Capacity {
    fn format(&self, f: defmt::Formatter) {
        defmt::write!(f, "{=str}", self.model())
    }
}

#[cfg(test)]
mod tests {
    extern crate std;

    use super::*;

    #[test]
    fn every_code_maps_back() {
        for code in 0..=255 {
            if let Some(capacity) = Capacity::from_code(code) {
                assert_eq!(capacity.code(), code);
            }
        }
        assert_eq!(Capacity::from_code(3), None);
    }

    #[test]
    fn the_model_is_the_nameplate() {
        let capacity = Capacity::from_code(12).unwrap();
        assert_eq!(capacity.supply(), Supply::SinglePhase100V);
        assert_eq!(capacity.watts(), 100);
        assert_eq!(capacity.model(), "VFnC3S-1001P");
        assert_eq!(Capacity::from_code(9).unwrap().model(), "VFnC3-2037P");
        assert_eq!(std::format!("{capacity:?}"), "VFnC3S-1001P");
    }
}
