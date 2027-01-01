//! What a verify needs for each byte of its map's peak, learned while the phase runs
//! (`spec/exec.md` §6 "Estimate", the second paragraph of rule 2; the rules in detail
//! are §6.1).
//!
//! [`VerifyRatio`] is pure. The pool tells it each job that completed
//! ([`VerifyRatio::completed`]), and has the jobs that have not started estimated
//! again when that changes the ratio ([`VerifyRatio::expected`]).

use crate::admission::JobKey;

/// This many jobs of the phase complete before their ratio replaces the constant.
pub(super) const LEARN_AFTER: usize = 32;

/// A factor on a map's peak, as a fraction. `over` is not 0.
#[derive(Debug, Clone, Copy)]
pub(super) struct Ratio {
    pub(super) times: u64,
    pub(super) over: u64,
}

impl Ratio {
    const ONE: Self = Self { times: 1, over: 1 };

    /// `peak` times the ratio, rounded down. Saturating.
    pub(super) fn of(self, peak: u64) -> u64 {
        let product = u128::from(peak) * u128::from(self.times) / u128::from(self.over);
        u64::try_from(product).unwrap_or(u64::MAX)
    }

    fn is_above(self, other: Self) -> bool {
        u128::from(self.times) * u128::from(other.over)
            > u128::from(other.times) * u128::from(self.over)
    }

    /// Above `other` by more than a tenth of it.
    fn is_a_tenth_above(self, other: Self) -> bool {
        let [this, that] = [(self, other.over), (other, self.over)]
            .map(|(ratio, over)| u128::from(ratio.times).saturating_mul(u128::from(over)));
        this.saturating_mul(10) > that.saturating_mul(11)
    }
}

/// With two decimals, rounded down.
impl std::fmt::Display for Ratio {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let hundredths = self.of(100);
        write!(f, "{}.{:02}", hundredths / 100, hundredths % 100)
    }
}

/// The ratio `q` of one verify.
#[derive(Debug)]
pub(super) struct VerifyRatio {
    /// By job: the peak of its map, if its estimate came from that.
    map_peaks: Vec<Option<u64>>,
    /// The constant: `q` is never above it.
    constant: Ratio,
    completed: usize,
    /// The largest ratio of the jobs that completed, within 1 and the constant.
    largest: Ratio,
    /// What the run's log has as the ratio.
    said: Ratio,
}

impl VerifyRatio {
    pub(super) fn new(map_peaks: Vec<Option<u64>>, constant: Ratio) -> Self {
        Self { map_peaks, constant, completed: 0, largest: Ratio::ONE, said: constant }
    }

    /// `job` completed with `peak` (0 is unknown). Whether that gives the jobs that have
    /// not started another estimate.
    pub(super) fn completed(&mut self, job: JobKey, peak: u64) -> bool {
        let Some(&Some(map)) = self.map_peaks.get(job) else { return false };
        if peak == 0 || map == 0 {
            return false;
        }
        self.completed += 1;
        let ratio = Ratio { times: peak, over: map };
        let ratio = if ratio.is_above(self.constant) { self.constant } else { ratio };
        let grows = ratio.is_above(self.largest);
        if grows {
            self.largest = ratio;
        }
        self.completed == LEARN_AFTER || (grows && self.completed > LEARN_AFTER)
    }

    /// The peak to expect of `job` with the ratio learned so far; `None` if its estimate
    /// did not come from its map.
    pub(super) fn expected(&self, job: JobKey) -> Option<u64> {
        self.map_peaks.get(job).copied().flatten().map(|map| self.largest.of(map))
    }

    /// The line for the run's log after [`VerifyRatio::completed`] said yes: for the first
    /// ratio, and for one more than a tenth above the last that the log has.
    pub(super) fn line(&mut self) -> Option<String> {
        let first = self.completed == LEARN_AFTER;
        if !first && !self.largest.is_a_tenth_above(self.said) {
            return None;
        }
        let was = std::mem::replace(&mut self.said, self.largest);
        Some(format!(
            "verify estimate: {} times the map's peak after {} jobs (was {was})",
            self.largest, self.completed
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const F: Ratio = Ratio { times: 14, over: 5 };

    /// A verify of 50 jobs whose maps needed 100 each.
    fn ratio() -> VerifyRatio {
        VerifyRatio::new(vec![Some(100); 50], F)
    }

    /// Jobs `from..to` complete with `peak`; how many of them changed the estimates.
    fn complete(r: &mut VerifyRatio, from: usize, to: usize, peak: u64) -> usize {
        (from..to).filter(|&job| r.completed(job, peak)).count()
    }

    /// §6 "Estimate": nothing is learned before 32 jobs of the phase completed.
    #[test]
    fn s6_verify_ratio_waits_for_32_jobs() {
        let mut r = ratio();
        assert_eq!(complete(&mut r, 0, 31, 150), 0);
        assert!(r.completed(31, 120), "the 32nd");
        assert_eq!(r.expected(40), Some(150), "the largest, not the last");
        let line = "verify estimate: 1.50 times the map's peak after 32 jobs (was 2.80)";
        assert_eq!(r.line().as_deref(), Some(line));
    }

    /// §6 "Estimate": only a job with a peak of its own and of its map counts, and only
    /// such a job is estimated again.
    #[test]
    fn s6_verify_ratio_counts_jobs_with_both_peaks() {
        let mut peaks = vec![Some(100); 40];
        peaks[0] = None;
        let mut r = VerifyRatio::new(peaks, F);
        assert!(!r.completed(0, 900), "estimated from another record");
        assert!(!r.completed(1, 0), "an unknown peak");
        assert_eq!(complete(&mut r, 2, 33, 150), 0);
        assert!(r.completed(33, 150));
        assert_eq!([r.expected(0), r.expected(39)], [None, Some(150)]);
    }

    /// §6 "Estimate": the ratio grows with a later job, and never falls again. The log
    /// has it where it grew by more than a tenth.
    #[test]
    fn s6_verify_ratio_grows_only() {
        let mut r = ratio();
        assert_eq!(complete(&mut r, 0, 32, 150), 1);
        assert!(r.line().is_some());
        assert!(!r.completed(32, 110));
        assert_eq!(r.expected(49), Some(150));
        assert!(r.completed(33, 165));
        assert_eq!((r.expected(49), r.line()), (Some(165), None), "a tenth is not more");
        assert!(r.completed(34, 166));
        let line = "verify estimate: 1.66 times the map's peak after 35 jobs (was 1.50)";
        assert_eq!((r.expected(49), r.line().as_deref()), (Some(166), Some(line)));
    }

    /// §6 "Estimate": the ratio stays within 1 and the constant.
    #[test]
    fn s6_verify_ratio_has_bounds() {
        let mut r = ratio();
        assert_eq!(complete(&mut r, 0, 32, 50), 1);
        assert_eq!(r.expected(49), Some(100), "not below 1");
        assert!(r.completed(32, 500));
        assert_eq!(r.expected(49), Some(280), "not above the constant");
        assert!(!r.completed(33, 600), "it is there already");
        let mut huge = VerifyRatio::new(vec![Some(u64::MAX); 33], F);
        assert_eq!(complete(&mut huge, 0, 32, u64::MAX), 1);
        assert_eq!(huge.expected(32), Some(u64::MAX));
    }
}
