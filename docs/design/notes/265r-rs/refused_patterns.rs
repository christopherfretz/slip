// The spellings rustc refuses in its privacy pass, which runs only when
// type checking found nothing: a second file, same rule (each marked line
// is an error with exactly that code).
#![forbid(unsafe_code)]
#![allow(dead_code, unused)]
include!("stubs.rs");
#[path = "kernel_digest.rs"]
mod metered;
#[path = "kernel_record.rs"]
mod metered_record;

mod inclusions {
    use crate::kiln::lex::Interner;
    use crate::kiln::pp::PpRecord;
    use crate::kiln::source::{FileId, SourceManager};
    use crate::metered_record::MeteredRecord;
    pub struct Inclusions(pub usize);
    pub(crate) fn build(
        record: MeteredRecord<'_>,
        _sm: &SourceManager,
        _interner: &Interner,
        _main_file: Option<FileId>,
    ) -> Inclusions {
        Inclusions(0)
    }
    // E5c, v8: destructuring.
    fn e5c(record: MeteredRecord<'_>) -> usize {
        let MeteredRecord { inner, .. } = record; //~ E0451
        inner.undefs().len()
    }
    // A view built outside the kernel (v15..v17: a raw record wrapped late).
    fn forge<'a>(r: &'a PpRecord, s: &'a std::cell::Cell<u64>) -> MeteredRecord<'a> {
        MeteredRecord { inner: r, steps: s } //~ E0451
    }
}

mod walk {
    use crate::metered::WorkStack;
    // E5c.
    fn destructure(s: WorkStack<u32>) -> Vec<u32> {
        let WorkStack { buf, .. } = s; //~ E0451
        buf
    }
}
fn main() {}
