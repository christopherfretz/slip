// WA-generic: a generic bound instead of the type.
//@ kernel-call E0308
#![forbid(unsafe_code)]
#![allow(dead_code, unused)]
include!("stubs.rs");
#[path = "kernel_record.rs"]
mod metered_record;
mod inclusions {
    use crate::kiln::lex::Interner;
    use crate::kiln::pp::PpRecord;
    use crate::kiln::source::{FileId, SourceManager};
    use crate::metered_record::MeteredRecord;
    
    pub struct Inclusions(pub usize);
    pub(crate) fn build<R: std::borrow::Borrow<PpRecord>>(record: &R, _sm: &SourceManager, _interner: &Interner, _main_file: Option<FileId>) -> Inclusions {
        Inclusions(0)
    }
}
fn main() {}
