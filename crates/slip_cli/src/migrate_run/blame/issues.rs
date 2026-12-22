//! WP-471. Route the same WP-477 findings to the ladder's physical sites
//! and units. No second reading of the ownership lists or spelling votes.
use super::{Address, Index, Matches, Round, Target, Value, What, json_u64, location};
use crate::migrate_run::issues::{Issue, Source};

impl Index<'_> {
    pub(super) fn issue(&self, source: &Source) -> Target {
        let moving = |key| self.survey.unit(key).filter(|u| self.movers.contains(u));
        match source {
            Source::Missing => Target::Unattributed,
            Source::Made { file, key } => {
                if self.content(file, true).is_none() {
                    return Target::Unattributed;
                }
                moving(*key).map_or(Target::Unattributed, Target::Unit)
            }
            Source::Pending { file, lo, hi } => {
                let mut found = Matches::default();
                let path = &self.image.files[*file].path;
                self.add(&mut found, Address { path, lo: *lo, hi: *hi, post: true }, 0);
                found.resolve()
            }
            Source::Spelling { file, lo, hi, key } => {
                let mut found = Matches::default();
                let path = &self.image.files[*file].path;
                self.add(&mut found, Address { path, lo: *lo, hi: *hi, post: true }, 0);
                if found.edited.is_empty() && found.unchanged.is_empty() {
                    found.units.extend(moving(*key));
                }
                found.resolve()
            }
        }
    }
}

impl Round {
    pub(super) fn issues(&mut self, index: &Index<'_>, issues: &[Issue], verify_round: u64) {
        for issue in issues {
            let target = index.issue(&issue.source);
            if target == Target::Unattributed {
                self.unplaced.insert(if issue.ownership() { "ownership" } else { "spelling" });
            }
            let mut record = issue.clone();
            if let Value::Object(fields) = &mut record.evidence {
                fields.push(("verify_round".into(), json_u64(verify_round)));
                match &target {
                    Target::Unit(key) => record.entity = Some(*key),
                    Target::Edited(site) | Target::Unedited(site) => {
                        fields.push(("site".into(), location(site)));
                    }
                    Target::Unattributed => {}
                }
            }
            self.refutations.push(record);
            self.complain(&target, issue.cause, What::Issue(issue.entity));
            self.add(None, issue.cause, target, issue.evidence.clone());
        }
    }

    pub(in super::super) fn issue_stop(&self) -> Option<&'static str> {
        crate::migrate_run::issues::unplaced(
            self.unplaced.contains("ownership"),
            self.unplaced.contains("spelling"),
        )
    }
}
