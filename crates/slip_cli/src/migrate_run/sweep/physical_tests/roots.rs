//! One key can sit in several openings that no edit writes, such as a forward
//! declaration and its definition. When no ladder site is recorded for the key,
//! its base hold cites the first of them (`spec/landed/migrate/WP-465.md`,
//! "Repair before another judgment").
use super::*;
use slip_reduce::fold::DeclarationRoot;

/// One edit and no insertion, with the edit's file and range.
fn one_edit() -> (EditSet, Vec<u8>, (u64, u64)) {
    let json = slip_model::json::parse(include_bytes!(
        "../../../../../slip_model/tests/golden/editset.json"
    ))
    .unwrap();
    let mut set = EditSet::from_json(&json).unwrap();
    set.edits.truncate(1);
    set.insertions.edits.clear();
    let write = &set.edits[0];
    let (path, at) = (set.files[write.file as usize].path.clone(), (write.lo, write.hi));
    (set, path, at)
}

fn no_edit() -> EditSet {
    let (mut set, ..) = one_edit();
    set.edits.clear();
    set
}

fn root(open: u64, sites: &[(u64, u64)]) -> DeclarationRoot {
    DeclarationRoot {
        open,
        end: open + 60,
        sites: sites.iter().copied().collect(),
        units: BTreeSet::from([OTHER]),
    }
}

/// The one site cited for `OTHER`, by the unchanged declarations and by the hold.
fn cited(table: &Physical, set: &EditSet) -> Site {
    let unchanged = Projection::unchanged_declarations(table, set);
    assert_eq!(unchanged.keys().collect::<Vec<_>>(), [&OTHER]);
    let held = Projection::default().base_only(&BTreeSet::from([OTHER]), &unchanged, table);
    assert_eq!(held.keys().collect::<Vec<_>>(), [&OTHER]);
    let cause = &held[&OTHER];
    assert_eq!((cause.pin, cause.reason), (None, "base"));
    assert_eq!(cause.site, unchanged[&OTHER]);
    cause.site.clone()
}

#[test]
fn wp568_key_in_two_unwritten_roots_cites_the_first_root() {
    let mut table = Physical::default();
    let pair = vec![root(0, &[(10, 16)]), root(100, &[(110, 116)])];
    table.roots.insert(FILE.to_vec(), pair.clone());
    assert_eq!(cited(&table, &no_edit()), site(FILE, 10, 16));
    // Files are taken in path order, whatever the offsets in them.
    table.roots.insert(b"/src/a.h".to_vec(), vec![root(200, &[(210, 216)])]);
    assert_eq!(cited(&table, &no_edit()), site(b"/src/a.h", 210, 216));
    table.roots.remove(b"/src/a.h".as_slice());
    table.roots.insert(b"/src/z.cpp".to_vec(), pair);
    assert_eq!(cited(&table, &no_edit()), site(FILE, 10, 16));
}

/// The edit writes the first root. The key still has a root left behind.
#[test]
fn wp568_a_written_root_does_not_hide_the_unwritten_one_after_it() {
    let (set, path, at) = one_edit();
    let later = (at.1 + 100, at.1 + 106);
    let mut table = Physical::default();
    table.roots.insert(path.clone(), vec![root(0, &[at]), root(at.1 + 90, &[later])]);
    assert_eq!(cited(&table, &set), site(&path, later.0, later.1));
}

/// The first root stays behind and a later one is written.
#[test]
fn wp568_a_written_root_after_an_unwritten_one_does_not_release_it() {
    let (set, path, at) = one_edit();
    let first = (at.0 - 8, at.0 - 2);
    let mut table = Physical::default();
    table.roots.insert(path.clone(), vec![root(0, &[first]), root(at.0 - 1, &[at])]);
    assert_eq!(cited(&table, &set), site(&path, first.0, first.1));
}

/// Readers can record several names at one opening. Any of them written moves
/// it. With none written the first is cited, and the opening when it has no name.
#[test]
fn wp568_a_root_is_written_at_any_site_and_cited_at_its_first() {
    let (set, path, at) = one_edit();
    let mut table = Physical::default();
    // The written name is the first of the two, then the second.
    for other in [(at.1 + 10, at.1 + 16), (at.0 - 1, at.0)] {
        table.roots.insert(path.clone(), vec![root(0, &[at, other])]);
        assert!(Projection::unchanged_declarations(&table, &set).is_empty());
        let first = at.min(other);
        assert_eq!(cited(&table, &no_edit()), site(&path, first.0, first.1));
    }
    table.roots.insert(path.clone(), vec![root(7, &[])]);
    assert_eq!(cited(&table, &set), site(&path, 7, 7));
}

/// A site is written only by an edit of its own file and its exact range.
#[test]
fn wp568_an_edit_of_another_file_or_range_leaves_a_root_unwritten() {
    let (set, path, at) = one_edit();
    for (file, range) in [
        (b"/src/other.cpp".to_vec(), at),
        (path.clone(), (at.0, at.1 + 1)),
        (path.clone(), (at.0 - 1, at.1)),
    ] {
        let mut table = Physical::default();
        table.roots.insert(file.clone(), vec![root(0, &[range])]);
        assert_eq!(cited(&table, &set), site(&file, range.0, range.1));
    }
}
