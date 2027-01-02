//! WP-1123 (`spec/landed/migrate/WP-1123.md`). One call of a read-only macro writes
//! declarations that only their file knows, and units on both sides name them. Those that
//! were to move stay in the plan, so its image has a reader. Nobody asked for these stays,
//! so it is not published, and the call is an item.
use super::{
    BTreeSet, Basis, Class, Digest, Encoder, FoldOutput, Judged, MACRO_SPLIT, NOT_WRITTEN,
    Projection, Row,
};
use slip_reduce::fold::SplitMacroLocals;

/// How many of the units on a side a message names.
const NAMED: usize = 5;

/// The calls of the plan that keep movers back. With `--back-out` units stay without a
/// line, and in a plan that looks past a collision others stay that no one asked for.
pub(in super::super) fn splits<'a>(
    p: &Projection,
    basis: &Basis<'_>,
    plan: &'a FoldOutput,
) -> impl Iterator<Item = &'a SplitMacroLocals> + use<'a> {
    let told = !basis.args.back_out && p.trace.past.plans == 0;
    plan.split_macro_locals.iter().filter(move |_| told)
}

/// Whether the subjects of an item of this kind are movers that stay in the plan.
pub(super) fn is_of_kept(kind: &str) -> bool {
    matches!(kind, NOT_WRITTEN | MACRO_SPLIT)
}

impl Judged<'_> {
    pub(super) fn splits(&self) -> impl Iterator<Item = &SplitMacroLocals> {
        splits(self.p, self.basis, self.plan)
    }

    pub(super) fn split(&self, split: &SplitMacroLocals) -> Row {
        let (path, lo) = &split.at;
        let mut row = Row::new(None, Class::Spelling, MACRO_SPLIT);
        row.at = Some(self.at(path, *lo));
        let [locals, staying, kept] =
            [&split.locals, &split.staying, &split.kept].map(|keys| self.names_in_words(keys));
        row.message = format!(
            "this call of a read-only macro writes {locals} for this file alone. {staying} names \
             them and stays, and {kept} names them and is to move. One call is in one namespace: \
             with a `stay` of what is to move, all of it stays. A second call of the macro in the \
             part that moves is an edit by hand"
        );
        row.subjects.clone_from(&split.kept);
        let mut said = Encoder::new();
        said.str(&locals).str(&staying).str(&kept);
        row.evidence = said.into_bytes();
        row
    }

    /// The names of `keys` in order, at most [`NAMED`].
    fn names_in_words(&self, keys: &BTreeSet<Digest>) -> String {
        let mut names: Vec<_> = keys.iter().map(|key| self.words_of(key, None)).collect();
        names.sort();
        let left = names.len().saturating_sub(NAMED);
        names.truncate(NAMED);
        let more = if left > 0 { format!(" and {left} more") } else { String::new() };
        names.join(", ") + &more
    }
}
