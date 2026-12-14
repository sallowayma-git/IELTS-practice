//! The one spaced-repetition scheduler, shared by words and practice passages.
//!
//! FSRS-6 with its published default parameters (py-fsrs, MIT). Pure: no clock
//! and no I/O; time is a count of days. One deliberate deviation: `Vague` is
//! not FSRS "Hard". Hard means "recalled with effort" and still lengthens the
//! interval. Here the learner says the memory is unclear, so the word must come
//! back sooner (see [`Memory::vague_stability`]).

use serde::{Deserialize, Serialize};

const W: [f64; 21] = [
    0.212, 1.2931, 2.3065, 8.2956, 6.4133, 0.8334, 3.0194, 0.001, 1.8722, 0.1666, 0.796, 1.4835, 0.0614, 0.2629,
    1.6483, 0.6014, 1.8729, 0.5425, 0.0912, 0.0658, 0.1542,
];

/// Share of reviews the learner should still recall on the due day.
pub const TARGET_RETENTION: f64 = 0.9;
/// An IELTS preparation is short: everything returns within one quarter.
pub const MAX_INTERVAL_DAYS: u32 = 90;
const MIN_STABILITY: f64 = 0.001;

/// What one answer says about the memory. The numbers are the stored contract.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(into = "u8", try_from = "u8")]
pub enum Grade {
    /// 不认识: not recalled.
    Forgot = 0,
    /// 模糊: not clearly remembered.
    Vague = 1,
    /// 认识: recalled.
    Good = 2,
    /// 很熟: recalled at once.
    Easy = 3,
}

impl From<Grade> for u8 {
    fn from(grade: Grade) -> Self {
        grade as u8
    }
}

impl TryFrom<u8> for Grade {
    type Error = String;

    fn try_from(value: u8) -> Result<Self, Self::Error> {
        match value {
            0 => Ok(Self::Forgot),
            1 => Ok(Self::Vague),
            2 => Ok(Self::Good),
            3 => Ok(Self::Easy),
            _ => Err(format!("invalid review grade: {value}")),
        }
    }
}

/// `stability`: days until recall falls to 90%. `difficulty`: 1 (easy) to 10.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Memory {
    pub stability: f64,
    pub difficulty: f64,
}

fn clamp_difficulty(value: f64) -> f64 {
    value.clamp(1.0, 10.0)
}

/// FSRS difficulty after a first answer, before clamping.
fn initial_difficulty(grade: Grade) -> f64 {
    W[4] - (W[5] * f64::from(grade as u8)).exp() + 1.0
}

impl Memory {
    /// The memory after the first answer ever given.
    pub fn first(grade: Grade) -> Self {
        Self {
            stability: W[grade as usize],
            difficulty: clamp_difficulty(initial_difficulty(grade)),
        }
    }

    /// Chance of recall `days` after the last review.
    pub fn retrievability(&self, days: f64) -> f64 {
        let decay = -W[20];
        let factor = TARGET_RETENTION.powf(1.0 / decay) - 1.0;
        (1.0 + factor * days.max(0.0) / self.stability).powf(decay)
    }

    /// The memory after answering `grade`, `days` after the last review.
    pub fn next(&self, grade: Grade, days: f64) -> Self {
        let recall = self.retrievability(days);
        let stability = match grade {
            Grade::Forgot => self.forgotten_stability(recall),
            Grade::Vague => self.vague_stability(recall),
            Grade::Good => self.recalled_stability(recall, 1.0),
            Grade::Easy => self.recalled_stability(recall, W[16]),
        };
        Self { stability: stability.max(MIN_STABILITY), difficulty: self.next_difficulty(grade) }
    }

    /// Whole days until the next review: stability is defined at the target
    /// retention, so it is the interval.
    pub fn interval_days(&self) -> u32 {
        self.stability.round().clamp(1.0, f64::from(MAX_INTERVAL_DAYS)) as u32
    }

    fn recalled_stability(&self, recall: f64, bonus: f64) -> f64 {
        let growth = W[8].exp()
            * (11.0 - self.difficulty)
            * self.stability.powf(-W[9])
            * (((1.0 - recall) * W[10]).exp() - 1.0);
        self.stability * (1.0 + growth * bonus)
    }

    fn forgotten_stability(&self, recall: f64) -> f64 {
        // Old SM-2 intervals can span millennia. Bound their influence on
        // both lapse grades without changing the migrated due date.
        let prior = self.stability.min(f64::from(MAX_INTERVAL_DAYS));
        let relearned = W[11]
            * self.difficulty.powf(-W[12])
            * ((prior + 1.0).powf(W[13]) - 1.0)
            * ((1.0 - recall) * W[14]).exp();
        relearned.min(prior / (W[17] * W[18]).exp())
    }

    /// Half forgotten: the geometric mean of the current memory and a lapse,
    /// never below a first vague answer, so repeated vague answers stay
    /// recoverable.
    fn vague_stability(&self, recall: f64) -> f64 {
        let current = self.stability.min(f64::from(MAX_INTERVAL_DAYS));
        (current * self.forgotten_stability(recall)).sqrt().max(W[Grade::Vague as usize])
    }

    fn next_difficulty(&self, grade: Grade) -> f64 {
        let change = -W[6] * (f64::from(grade as u8) - 2.0);
        let moved = self.difficulty + change * (10.0 - self.difficulty) / 9.0;
        clamp_difficulty(W[7] * initial_difficulty(Grade::Easy) + (1.0 - W[7]) * moved)
    }

    /// FSRS's own conversion of an SM-2 ease factor and interval (days).
    pub fn from_sm2(ease: f64, interval: f64) -> Self {
        let stability = interval.max(1.0);
        let growth = W[8].exp() * stability.powf(-W[9]) * (((1.0 - TARGET_RETENTION) * W[10]).exp() - 1.0);
        Self { stability, difficulty: clamp_difficulty(11.0 - (ease - 1.0) / growth) }
    }
}

#[cfg(test)]
mod tests {
    use super::Grade::{Easy, Forgot, Good, Vague};
    use super::*;

    const GRADES: [Grade; 4] = [Forgot, Vague, Good, Easy];

    /// Intervals when every review happens on its due day.
    fn on_time(grades: &[Grade]) -> Vec<u32> {
        let mut memory: Option<Memory> = None;
        grades
            .iter()
            .map(|&grade| {
                let next = match memory {
                    None => Memory::first(grade),
                    Some(old) => old.next(grade, f64::from(old.interval_days())),
                };
                memory = Some(next);
                next.interval_days()
            })
            .collect()
    }

    #[test]
    fn repeated_good_matches_the_official_fsrs_vector() {
        // py-fsrs tests/test_basic.py: 2, 11, 46, 163, 498 without an interval cap.
        let mut memory = Memory::first(Good);
        let mut intervals = vec![memory.stability.round()];
        for _ in 0..3 {
            memory = memory.next(Good, memory.stability.round());
            intervals.push(memory.stability.round());
        }
        assert_eq!(intervals, [2.0, 11.0, 46.0, 163.0]);
    }

    #[test]
    fn stability_is_the_day_recall_reaches_the_target() {
        let memory = Memory { stability: 15.0, difficulty: 5.0 };
        assert!((memory.retrievability(0.0) - 1.0).abs() < 1e-12);
        assert!((memory.retrievability(15.0) - TARGET_RETENTION).abs() < 1e-12);
        assert!(memory.retrievability(30.0) < TARGET_RETENTION);
    }

    #[test]
    fn vague_shortens_and_stays_recoverable() {
        let start = [Forgot, Vague, Good, Good];
        let after = |tail: &[Grade]| on_time(&[&start[..], tail].concat());
        assert_eq!(after(&[Vague; 6]), [1, 1, 3, 8, 3, 1, 1, 1, 1, 1]);
        assert_eq!(after(&[Vague, Good, Good, Good]), [1, 1, 3, 8, 3, 7, 14, 27]);
        assert_eq!(after(&[Forgot, Good, Good, Good]), [1, 1, 3, 8, 1, 2, 4, 7]);
        assert_eq!(on_time(&[Good, Good, Good, Vague, Good, Good]), [2, 11, 46, 12, 38, 90]);
    }

    #[test]
    fn grades_keep_their_order_for_every_memory_and_delay() {
        for tenths in (1..5000).step_by(7) {
            let stability = f64::from(tenths) / 10.0;
            for difficulty in 1..=10 {
                let memory = Memory { stability, difficulty: f64::from(difficulty) };
                let before = memory.interval_days();
                for share in [0.1, 0.5, 1.0, 2.0, 5.0] {
                    let days = (stability * share).round().max(1.0);
                    let [forgot, vague, good, easy] = GRADES.map(|grade| memory.next(grade, days).interval_days());
                    let ordered = forgot <= vague && vague <= before && before <= good && good <= easy;
                    let shorter = before < 3 || vague < before;
                    assert!(ordered && shorter, "S={stability} D={difficulty} after {days}");
                }
            }
        }
    }

    #[test]
    fn a_late_success_grows_more_than_an_early_one() {
        let memory = Memory { stability: 10.0, difficulty: 5.0 };
        let grown = |days: f64| memory.next(Good, days).stability;
        assert!(grown(3.0) < grown(10.0) && grown(10.0) < grown(20.0));
    }

    #[test]
    fn extreme_legacy_intervals_shrink_on_a_lapse() {
        let old = Memory::from_sm2(2.5, 1_000_000.0);
        let forgot = old.next(Forgot, 1.0).interval_days();
        let vague = old.next(Vague, 1.0).interval_days();
        assert!(forgot < vague && vague < MAX_INTERVAL_DAYS);
    }

    #[test]
    fn sm2_state_converts_to_the_same_interval() {
        let memory = Memory::from_sm2(2.5, 15.0);
        assert_eq!(memory.interval_days(), 15);
        assert!((1.0..=10.0).contains(&memory.difficulty));
        assert!(Memory::from_sm2(1.3, 15.0).difficulty > memory.difficulty);
        assert_eq!(Memory::from_sm2(2.5, 0.0).interval_days(), 1);
        assert_eq!(Memory::from_sm2(2.5, 4131.0).interval_days(), MAX_INTERVAL_DAYS);
    }
}
