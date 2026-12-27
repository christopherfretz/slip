import re,os
os.chdir('$BUILD/wt/794')
def sub(p,pairs):
    s=open(p).read()
    for a,b in pairs:
        assert s.count(a)==1,(p,a[:60],s.count(a)); s=s.replace(a,b)
    open(p,'w').write(s)
sub('crates/slip_verify/src/outcome.rs',[
('''/// whole, or its keys are off. `unkeyed` is the one sentinel R3 waives.
const NOT_WHOLE: [&str; 7] = [''','''/// whole, or its keys are off. `unkeyed` is the one sentinel R3 waives.
///
/// `lookup-incomplete` is no sentinel: the front end marks one lookup whose set
/// can lack a candidate, and it can lack the same one in both images. A row
/// with it shows nothing by being equal, so its reader is refused here and is
/// not one of [`equal_undecided`]: no compiler is asked about it.
const NOT_WHOLE: [&str; 8] = ['''),
('''    "unaccounted substitution/kind",
];

/// The counters R5''','''    "unaccounted substitution/kind",
    "unaccounted substitution/lookup-incomplete",
];

/// The counters R5'''),
])
sub('crates/slip_verify/tests/outcome.rs',[
('''        "unaccounted substitution/kind",
    ] {
        let mut c = Case::good();
        c.pre[0].causes''','''        "unaccounted substitution/kind",
        LOOKUP_INCOMPLETE,
    ] {
        let mut c = Case::good();
        c.pre[0].causes'''),
('''#[test]
fn wp794_undecided_rows_are_equal_only_as_a_whole() {''','''/// The cause of a lookup whose set can lack a candidate.
const LOOKUP_INCOMPLETE: &str = "unaccounted substitution/lookup-incomplete";

/// A row with [`LOOKUP_INCOMPLETE`] is never an equal row, whatever the other
/// image has: the same candidate can be missing in both. The reader is not
/// listed for the comparison of what its compiler emits, but refused by R5
/// (`wp794_a_reader_of_equal_undecided_rows_is_listed_and_not_accepted`).
#[test]
fn wp794_a_lookup_set_that_can_lack_a_candidate_is_no_equal_row() {
    type Causes = &'static [&'static str];
    let only: Causes = &[LOOKUP_INCOMPLETE];
    let beside: Causes = &[UNACC, LOOKUP_INCOMPLETE];
    let plain: Causes = &[UNACC];
    let case = |pre: Causes, post: Causes| {
        let mut c = Case::good();
        c.pre = vec![facts(1, pre, "vector"), facts(2, &[DIVERGED], "map")];
        c.post = vec![facts(1, post, "vector"), facts(2, &[DIVERGED], "map")];
        c
    };
    assert_eq!(case(plain, plain).equal_undecided(&[]), Some(2));
    let marked = [(only, only), (beside, beside), (only, plain), (plain, only), (beside, plain)];
    for (pre, post) in marked {
        let c = case(pre, post);
        assert_eq!(c.equal_undecided(&[]), None, "{pre:?} {post:?}");
        assert_eq!(c.run().unwrap_err().rule(), "r5", "{pre:?} {post:?}");
    }
}

#[test]
fn wp794_undecided_rows_are_equal_only_as_a_whole() {'''),
])
sub('crates/slip_verify/tests/run/migration.rs',[
('''    let none = [
        ("the count is missing", listed(false, false, shard(&[refused]))),
''','''    let not_whole = ("verify.outcome.refused.r5", 1);
    let none = [
        ("the count is missing", listed(false, false, shard(&[refused]))),
        ("a set or a table is not whole", listed(false, false, shard(&[not_whole]))),
'''),
])
sub('spec/verify.md',[
('''     (`substitution/off`, `/prefix-keys`, `/module-keys`,
     `/module-keys-left-out`, `/incomplete`, `/local`, `/kind`).
''','''     (`substitution/off`, `/prefix-keys`, `/module-keys`,
     `/module-keys-left-out`, `/incomplete`, `/local`, `/kind`), or the
     cause of a lookup whose set can lack a candidate
     (`/lookup-incomplete`): the same one can be missing in both images.
'''),
])
sub('spec/landed/migrate/WP-794.md',[
('''- a table that is not whole, where a missing row would not show.
''','''- a table that is not whole, where a missing row would not show, or a lookup
  whose set can lack a candidate (`substitution/lookup-incomplete`). Such a
  reader is refused at once, and no compiler is asked about it.
'''),
])
s=open('docs/wp/WP-794.md').read(); i=s.index('\nWP-807, after this package')
s=s[:i]+'''
WP-807, after this package and the move of the front-end pin: the front end
then marks a lookup set in which a candidate can be missing. A substitution row
with that mark has the cause `substitution/lookup-incomplete` and is never an
equal undecided row: `equal_undecided` in `crates/slip_verify/src/outcome.rs`
decides what is equal, and its closure `whole` reads the list `NOT_WHOLE`, which
has the word. Such a reader is refused at once, without the comparison. What is
owed is the marked set in an ordinary function body, which has no row.
'''
open('docs/wp/WP-794.md','w').write(s)
