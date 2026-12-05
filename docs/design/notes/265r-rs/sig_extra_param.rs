// N10, WA-1: the raw record beside the view, as one more parameter.
//@ kernel-call E0061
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
    pub(crate) fn build(record: MeteredRecord<'_>, raw: &PpRecord, _sm: &SourceManager, _interner: &Interner, _main_file: Option<FileId>) -> Inclusions {
        Inclusions(0)
    }
}
fn main() {}
