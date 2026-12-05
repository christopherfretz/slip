// wa-generic-where: by value, bound in a where clause. The view implements no such trait.
//@ kernel-call E0277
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
    pub(crate) fn build<R>(
        record: R,
        _sm: &SourceManager,
        _interner: &Interner,
        _main_file: Option<FileId>,
    ) -> Inclusions
    where
        R: std::borrow::Borrow<PpRecord>,
    {
        Inclusions(0)
    }
}
fn main() {}
