#!/usr/bin/env python3
"""r2-apply-partb.py <worktree>: puts WP-574's part B in: the linkage-block test and the doc correction. Run after WP-571 is merged."""
import pathlib,sys
w=pathlib.Path(sys.argv[1]); here=pathlib.Path(__file__).parent
(w/"crates/slip_cli/tests/migrate_run/wp574_ties.rs").write_text((here/"r2-wp574_ties-with-linkage-test.rs").read_text())
p=w/"docs/wp/WP-574.md"; s=p.read_text()
def rep(a,b):
    global s
    assert s.count(a)==1,(s.count(a),a); s=s.replace(a,b)
rep("- Needs: WP-243, WP-471\n","- Needs: WP-243, WP-471, WP-571\n")
rep('''- the known limit of `using enum` (see''','''- (ladders) a tied directive in a linkage block, beside a definition whose declaration
  another file holds; the same where another tie makes that one, and where a stay by
  policy is in the block instead. The ordinary run publishes nothing;
- such a split beside an assert on two sides: the split is repaired, the rest is
  published, and the assert's reader is listed;
- the known limit of `using enum` (see''')
i=s.index("- With the site ladders, when one file's opening is refused because its\n")
s=s[:i].rstrip("\n")+'''

## A tie in a block that no cut can split

A tie can hold a directive inside a linkage block (`extern "C++" { }`), which no cut can
split. The opening is refused, so a definition beside the directive stays with it. With
the site ladders no pin follows from a refusal, and the declaration of that entity in
another file still moved: the image did not link. The tie is the cause. Without this
work package the run stopped with `content_key_split` and published nothing. So this
package needs WP-571, whose gate refutes an image that splits a mover; the entity then
stays whole (`wp574_a_tie_in_a_linkage_block_splits_no_entity`).

A refusal that no tie causes did the same before this work package, and WP-571 covers it
as well: a stay by policy in such a block (the same test), and a directive with no key or
a macro body with a stay (`wp571_a_refused_opening_keeps_the_declaration`).

After a split WP-571 publishes only an image whose readers verify accepts, each by its
own comparison. A reader listed as `stale` passes that: its comparison agrees, and only
the run is not verified. So an assert on two sides withholds nothing there
(`wp574_a_repaired_split_beside_an_assert_on_two_sides_publishes`).
'''
p.write_text(s)
