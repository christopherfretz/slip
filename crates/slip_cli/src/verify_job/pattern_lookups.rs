//! What a changed lookup of an accepted template found, where no
//! instantiation of the command uses it (WP-730; `spec/verify.md` §9.3).
//! Nothing compared what such a site selects, so the report names its line
//! and the declarations that it lost and gained. No verdict reads any of it.
use slip_digest::{Input, display_name};
use slip_kiln::kiln::ast::DeclId;
use slip_kiln::kiln::source::Loc;
use slip_model::relaxed::{
    Accepted, Declarations, RelaxedSite, RelaxedUnit, SetElem, Uninstantiated,
};

/// The declarations of the post-image that the sites of one comparison
/// gained: the entry of `accepted`, the entry of its `uninstantiated`, and
/// the numbers of the declarations in the parse of the post-image.
pub type Gained = Vec<(usize, usize, Vec<u32>)>;

/// Fills `uninstantiated` of each accepted pair, but for the names that only
/// the post-image's parse knows. `input` is the pre-image's.
pub fn of_pre_image(
    accepted: &mut [Accepted],
    input: &Input<'_>,
    pre: &[RelaxedUnit],
    post: &[RelaxedUnit],
) -> Gained {
    let mut found = Vec::new();
    for (i, a) in accepted.iter_mut().enumerate() {
        for site in a.changed.iter().filter(|c| c.rows == 0 && !c.is_string()) {
            let at = |units| site_of(units, a, site.index);
            let (Some(before), Some(after)) = (at(pre), at(post)) else { continue };
            let line = line(input, before.source.loc, &a.file);
            let lost = named(input, &only(before, after));
            found.push((i, a.uninstantiated.len(), only(after, before)));
            let gained = Declarations::default();
            a.uninstantiated.push(Uninstantiated { index: site.index, line, lost, gained });
        }
    }
    found
}

/// Names what the sites gained. `input` is the post-image's.
pub fn of_post_image(accepted: &mut [Accepted], input: &Input<'_>, gained: &Gained) {
    for (entry, site, decls) in gained {
        accepted[*entry].uninstantiated[*site].gained = named(input, decls);
    }
}

fn site_of<'a>(units: &'a [RelaxedUnit], a: &Accepted, index: u64) -> Option<&'a RelaxedSite> {
    let unit = units.iter().find(|u| (u.class, u.key) == (a.class, a.key))?;
    unit.sites.get(usize::try_from(index).ok()?)
}

/// The declarations of the elements that `has` has and `lacks` does not.
fn only(has: &RelaxedSite, lacks: &RelaxedSite) -> Vec<u32> {
    let absent =
        |e: &SetElem| lacks.elems.binary_search_by(|o| o.ref_bytes.cmp(&e.ref_bytes)).is_err();
    let decls = has.elems.iter().zip(&has.source.decls);
    decls.filter(|(e, _)| absent(e)).map(|(_, d)| *d).collect()
}

/// The names of `decls`, each with the place of its declaration.
fn named(input: &Input<'_>, decls: &[u32]) -> Declarations {
    let name = |raw| {
        let decl = DeclId::try_new(raw)?;
        let name = display_name(input.ast, decl);
        let at = input.sm.line_col(input.ast.decls.get(decl).loc()).map(|p| {
            let path = (input.subject_path)(p.file);
            format!("{name} at {}:{}", String::from_utf8_lossy(&path), p.line)
        });
        Some(at.unwrap_or(name))
    };
    Declarations::new(decls.iter().filter_map(|d| name(*d)).collect())
}

/// The line of `loc`, 0 when it is not in `file`: a site can be spelled in
/// a file that the template's own includes.
fn line(input: &Input<'_>, loc: u32, file: &[u8]) -> u64 {
    let at = input.sm.line_col(Loc::from_raw(loc));
    at.filter(|p| (input.subject_path)(p.file) == file).map_or(0, |p| u64::from(p.line))
}
