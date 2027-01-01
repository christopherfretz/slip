# KD4 — a using-directive statement that is added in a block makes the outcome digest another one

A request from Slip to Kiln. **Not sent yet.** Found by WP-1076 at Slip's pin `546ef857e`, through
`slip migrate run --judged-control --outcome-digest only`, gnu++23. **Still `different` at pin `b8bfcb5d3db7`**
(2027-01-01, the program below with the plan changed for the run so that it writes the pair): the one item is
`digest_different` for `main()`, one live row not equal, and the one record is `Changed` for `main()`.

## The program

```cpp
// m.h, read-only
namespace legacy { namespace tools { inline int keep() { return 3; } } }
#define KEEP() keep()
#define GRADE() grade()
// kit.h, before                                  after
namespace legacy { namespace tools {              namespace acme { namespace tools {
inline int grade() { return 4; } } }              inline int grade() { return 4; } } }
// main.cpp
int main() {
  using namespace legacy::tools;                  // before
  using namespace ::legacy::tools; using namespace ::acme::tools;    // after
  return GRADE() + KEEP() - 7;
}
```

`grade` moves from `legacy` to `acme` and `keep` stays. Both are used through the directive by macros in read-only
text, so no use can be written in full. Both names in the block are the one text that is right: g++ 13, g++ 14 and
clang 19 accept both programs, each returns 0, and at `-O0` the code of `main` is the same but for the name
`acme`.

The outcome digest of the move `legacy -> acme: tools::grade` is **`different`**, for the one row `main()`.

## Cause, as far as we read it

`Walker::compound` (`kiln_sema/src/outcome/stmt.rs`) writes the number of the statements of a block and then each of
them, and `decl_stmt` the number of the declarations. A `UsingDirective` in it is an empty item
(`local_decl` in `outcome/local.rs`): what it names is written where it is used. So the directive itself says
nothing, but the statement that holds it is counted.

At namespace scope a directive is in no row, and an added one leaves the digest equal.

## What Slip needs

A block in which a statement that declares nothing but using-directives is added, taken away or divided has an equal
digest, if all that is resolved in the block is equal. That is what the digest says of the names already: a use
that finds another entity through the added directive is a difference at the use.

`using` declarations, `using enum`, alias declarations, `typedef`s and namespace aliases are empty items too. Slip
adds none of them to a block today, so this request is for using-directives alone.

One place needs care: such a statement as the whole body of an `if` or a loop, or under a label, has a place
in the tree and not only in a list.

## Until then

A form of a directive that adds a statement in a block is refused, closed. The other forms remain: the new name
alone, and the old one kept with the uses written in full. With an equal digest nothing in the judge has to change:
an equal digest is accepted over verify's records already
(`spec/landed/migrate/WP-979.md`). The plan writes no pair in a block today, and the judge offers one where the
image has an error at the directive.
