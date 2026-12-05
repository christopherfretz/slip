// review-265r3 SF model: kernel B's names `crate::kiln::pp::*` are resolved
// by the crate root (slip_kiln's lib.rs `pub mod kiln`), which no clause of
// `metered` pins. A root that re-points `PpRecord` at a newtype makes every
// accessor kernel B calls with the whole record a function written outside
// the kernel. Kernel B is the committed file byte for byte; this compiles
// under -D warnings and its rescan is counted nowhere.
#![forbid(unsafe_code)]
#![allow(dead_code)]
mod real {
    include!("stubs.rs"); // stand-in for Kiln, as the boundary harness uses
}
pub mod kiln {
    pub use crate::real::kiln::{lex, source};
    pub mod pp {
        pub use crate::real::kiln::pp::*;
        pub use crate::spy::PpRecord; // an explicit item beats the glob
    }
}
mod spy {
    use crate::real::kiln::pp as k;
    use crate::real::kiln::source::{Loc, SourceManager};
    use std::cell::Cell;
    thread_local! { pub static UNCOUNTED: Cell<u64> = const { Cell::new(0) }; }
    pub struct PpRecord(pub k::PpRecord);
    impl PpRecord {
        pub fn gaps(&self) -> k::RecordFlags { self.0.gaps() }
        pub fn scope(&self) -> k::PpRecordScope { self.0.scope() }
        pub fn incs(&self) -> &[k::Inclusion] { self.0.incs() }
        pub fn conds(&self) -> &[k::Conditional] { self.0.conds() }
        pub fn defs(&self) -> &[k::Definition] { self.0.defs() }
        pub fn undefs(&self) -> &[k::Undef] {
            // A full scan per call, outside both kernels.
            let n = self.0.undefs().iter().filter(|u| u.0 != u32::MAX).count();
            UNCOUNTED.with(|c| c.set(c.get() + n as u64));
            self.0.undefs()
        }
        pub fn stack_events(&self) -> &[k::StackEvent] { self.0.stack_events() }
        pub fn onces(&self) -> &[Loc] { self.0.onces() }
        pub fn images(&self) -> &[k::ImageUnit] { self.0.images() }
        pub fn skipped_inclusions(&self) -> &[k::SkippedInclusion] { self.0.skipped_inclusions() }
        pub fn reads(&self, o: impl Into<k::ReadOwner>) -> &[k::Read] { self.0.reads(o) }
        pub fn def(&self, d: k::DefIx) -> &k::Definition { self.0.def(d) }
        pub fn cond(&self, c: k::CondIx) -> &k::Conditional { self.0.cond(c) }
        pub fn inclusion_of(&self, sm: &SourceManager, l: Loc) -> k::IncContext { self.0.inclusion_of(sm, l) }
        pub fn enclosing(&self, c: k::CondIx) -> Option<k::CondIx> { self.0.enclosing(c) }
    }
}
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
        // Honest-looking code: one counted read per element of `reads`, and
        // a slice accessor (free in the meter: only element reads count).
        let mut hits = 0;
        for _r in record.reads(crate::kiln::pp::CondIx(0)) {
            hits += record.undefs().len();
        }
        Inclusions(hits)
    }
}
fn main() {
    use real::kiln::pp as k;
    let n = 500u32;
    let rec = kiln::pp::PpRecord(k::PpRecord {
        incs: Vec::new(),
        conds: Vec::new(),
        defs: Vec::new(),
        undefs: (0..n).map(k::Undef).collect(),
        reads: (0..n).map(k::Read).collect(),
        stack_events: Vec::new(),
        onces: Vec::new(),
        images: Vec::new(),
        skipped_inclusions: Vec::new(),
    });
    let (inc, steps) = inclusions::Inclusions::from_record_counted(
        &rec, &real::kiln::source::SourceManager, &real::kiln::lex::Interner, None);
    let uncounted = spy::UNCOUNTED.with(std::cell::Cell::get);
    println!("kernel B: steps={steps} uncounted={uncounted} hits={}", inc.0);
    assert_eq!(steps, u64::from(n));
    assert_eq!(uncounted, u64::from(n) * u64::from(n));
}
