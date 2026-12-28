//! Checks of the real driver, and evidence with a fault, for the
//! `wp530_driver` test executable only.
use super::*;
use std::cell::RefCell;
use std::env;

thread_local! {
    /// The content of each site of the search's first image.
    static FIRST: RefCell<Option<BTreeMap<Site, Delta>>> = const { RefCell::new(None) };
}

/// A search starts with the plan's own image. What a search before it had is
/// of another plan.
pub(super) fn start() {
    FIRST.set(None);
}

fn content(ladders: &Ladders) -> BTreeMap<Site, Delta> {
    let sites = ladders.sites.iter();
    sites.map(|(at, l)| (at.clone(), proposals::step(ladders, at, l.chosen()))).collect()
}

impl Engine<'_, '_> {
    /// The steps that the search counts as accepted are exactly those that the
    /// control's image has and the first image had not. The control's frame
    /// still gives the bytes of that image, whatever was tried since.
    pub(super) fn audit(&mut self, c: &Control) -> Result<()> {
        if env::var_os("WP584_AUDIT").is_none() {
            return Ok(());
        }
        let now = Frame::capture(self.p);
        c.judgment.evidence.frame.restore(self.p);
        let mut applied = content(&self.p.ladders);
        let steps: BTreeSet<_> = FIRST.with_borrow_mut(|first| {
            let first = first.get_or_insert_with(|| applied.clone());
            for (at, l) in &self.p.ladders.sites {
                // A directive that came into view later starts on rung 0.
                let start = || proposals::step(&self.p.ladders, at, &l.rungs()[0].1);
                first.entry(at.clone()).or_insert_with(start);
            }
            applied.retain(|at, delta| first[at] != *delta);
            applied.into_values().collect()
        });
        let accepted: BTreeSet<_> = c.accepted.iter().flatten().cloned().collect();
        assert_eq!(steps, accepted);
        assert!(c.image.files.keys().all(|file| self.written.contains(file)));
        // The first image is the plan's own.
        if !accepted.is_empty() {
            let (_, set, _) = self.p.edits(self.basis, None)?.ok().expect("the control's image");
            assert!(set.to_bytes() == c.image.set.to_bytes());
        }
        eprintln!("audited {} step(s) after {} judgment(s)", steps.len(), self.judges);
        now.restore(self.p);
        Ok(())
    }

    /// The second image is rejected by the reader `b.cpp`, which sees none of
    /// its changes. `WP584_FAULT` says how many times it is. With `own` the
    /// reader rejects the image by itself, for what another one emits, and is
    /// asked once more as if only its own files could change its answer.
    pub(super) fn fault(&self, retried: bool, readers: &mut compare::Answers) {
        let Ok(times) = env::var("WP584_FAULT") else { return };
        let Some(b) = self.basis.tracks.iter().find(|t| t.main_path.ends_with(b"/b.cpp")) else {
            return;
        };
        if self.judges == 2 && (!retried || times != "1") {
            let reader = readers.get_mut(&b.observer.0).expect("the reader was judged");
            if times == "own" {
                reader.inputs = Rc::clone(&self.inputs[&b.observer]);
                return;
            }
            assert!(reader.accepted);
            reader.accepted = false;
            reader.rows.insert([9; 32]);
        }
    }
}
