// Stand-ins for the Kiln types kernel B names (the real ones are Kiln's).
// `include!`d at the root of each model crate.
#[allow(dead_code)]
pub mod kiln {
    pub mod lex {
        pub struct Interner;
    }
    pub mod source {
        pub struct SourceManager;
        #[derive(Clone, Copy)]
        pub struct FileId(pub u32);
        #[derive(Clone, Copy)]
        pub struct Loc(pub u32);
    }
    pub mod pp {
        use super::source::{Loc, SourceManager};
        pub struct Inclusion(pub u32);
        pub struct Conditional(pub u32);
        pub struct Definition(pub u32);
        pub struct Undef(pub u32);
        pub struct Read(pub u32);
        #[derive(Clone, Copy)]
        pub struct DefIx(pub u32);
        #[derive(Clone, Copy)]
        pub struct CondIx(pub u32);
        pub struct ReadOwner(pub u32);
        impl From<CondIx> for ReadOwner {
            fn from(c: CondIx) -> Self {
                ReadOwner(c.0)
            }
        }
        #[derive(Clone, Copy)]
        pub struct RecordFlags(pub u8);
        #[derive(Clone, Copy)]
        pub struct PpRecordScope(pub u8);
        #[derive(Clone, Copy)]
        pub struct IncContext(pub u32);
        pub struct PpRecord {
            pub(crate) incs: Vec<Inclusion>,
            pub(crate) conds: Vec<Conditional>,
            pub(crate) defs: Vec<Definition>,
            pub(crate) undefs: Vec<Undef>,
            pub(crate) reads: Vec<Read>,
        }
        impl PpRecord {
            pub fn gaps(&self) -> RecordFlags { RecordFlags(0) }
            pub fn scope(&self) -> PpRecordScope { PpRecordScope(0) }
            pub fn incs(&self) -> &[Inclusion] { &self.incs }
            pub fn conds(&self) -> &[Conditional] { &self.conds }
            pub fn defs(&self) -> &[Definition] { &self.defs }
            pub fn undefs(&self) -> &[Undef] { &self.undefs }
            pub fn reads(&self, _o: impl Into<ReadOwner>) -> &[Read] { &self.reads }
            pub fn def(&self, d: DefIx) -> &Definition { &self.defs[d.0 as usize] }
            pub fn cond(&self, c: CondIx) -> &Conditional { &self.conds[c.0 as usize] }
            pub fn inclusion_of(&self, _sm: &SourceManager, l: Loc) -> IncContext { IncContext(l.0) }
            pub fn enclosing(&self, _c: CondIx) -> Option<CondIx> { None }
        }
    }
}
