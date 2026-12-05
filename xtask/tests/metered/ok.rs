// Positive control: the allowed spellings compile, and every read is counted.
#![forbid(unsafe_code)]
#![allow(dead_code)]
include!("stubs.rs");
#[path = "kernel_digest.rs"]
mod metered;
#[path = "kernel_record.rs"]
mod metered_record;

mod inclusions {
    use crate::kiln::lex::Interner;
    use crate::kiln::source::{FileId, SourceManager};
    use crate::metered_record::MeteredRecord;
    pub struct Inclusions(pub usize);
    pub(crate) fn build(
        record: MeteredRecord<'_>,
        _sm: &SourceManager,
        _interner: &Interner,
        _main_file: Option<FileId>,
    ) -> Inclusions {
        // N10's rescan, written the only way left: through the view.
        let mut hits = 0;
        for r in record.reads(crate::kiln::pp::CondIx(0)) {
            if record.undefs().iter().any(|u| u.0 == r.0) {
                hits += 1;
            }
        }
        hits += record.defs().len() + usize::from(record.incs().get(0).is_some());
        let _ = &record.conds()[0];
        Inclusions(hits)
    }
}

struct Decls(Vec<u32>);
impl metered::ListStore<u32> for Decls {
    fn empty() -> Self { Decls(Vec::new()) }
    fn push(&mut self, item: u32) { self.0.push(item) }
    fn len(&self) -> usize { self.0.len() }
    fn as_slice(&self) -> &[u32] { &self.0 }
}

fn main() {
    use kiln::pp::*;
    let rec = PpRecord {
        incs: vec![Inclusion(0)],
        conds: vec![Conditional(0)],
        defs: (0..7).map(Definition).collect(),
        undefs: (100..110).map(Undef).collect(),
        reads: (0..5).map(Read).collect(),
        stack_events: Vec::new(),
        onces: Vec::new(),
        images: Vec::new(),
        skipped_inclusions: Vec::new(),
    };
    let (inc, steps) = inclusions::Inclusions::from_record_counted(
        &rec, &kiln::source::SourceManager, &kiln::lex::Interner, None);
    // 5 reads + 5 x 10 undefs (no hit, so `any` visits all) + get + index.
    assert_eq!((inc.0, steps), (8, 5 + 50 + 1 + 1));

    let mut s = metered::WorkStack::new(1u32);
    s.extend([2, 3, 4]);
    assert!(s.iter().any(|x| *x == 4));
    let mut n = 0;
    for _ in &s { n += 1; }
    assert_eq!((n, s.pop(), s.take_visits()), (4, Some(4), 4 + 4 + 1));

    let mut c = metered::ChainList::<Decls>::new();
    c.push(7); c.push(8);
    assert_eq!((c.len(), c.iter().count(), c.take_visits()), (2, 2, 2));
    println!("ok: record steps {steps}");
}
