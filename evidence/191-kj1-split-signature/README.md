# Kiln WP-5210 split-signature identity

Kiln PR #1684 at `22f4b29d18e4d98f69816b024c8ee26bb42e8538`,
`spec/ast.md` §18.12.9, supplies the exact expression-name lookup row and
its complete definition-time found set. These two images both preserve
the two qualified overloads. The declarations of `f` move, while the
signature's `legacy::Stay` remains in place.

The probe asks `definition_candidate_row` for the terminal `f` token
range in the template body and calls `definition_candidates` on that
row. No call is instantiated. Each image has two `Closed` candidates
with `Qualified` lookup and no using shadows.

| Input to the Kiln encoder | Semantic identities of the closed set |
|---|---|
| `pre.cpp`, no rule | `legacy::f(T, legacy::Stay)`, `legacy::f(T*, legacy::Stay)` |
| `pre.cpp`, `legacy` to `acme` | `acme::f(T, acme::Stay)`, `acme::f(T*, acme::Stay)` |
| `post.cpp`, no rule | `acme::f(T, legacy::Stay)`, `acme::f(T*, legacy::Stay)` |

The expected correspondence changes the function owner and preserves
the identity of the parameter type. The original-to-revised prefix rule
rewrites both. The all-moved control checks that the same rule produces
matching keys when both really move. The key bytes are opaque. These
signatures show the semantic inputs, and the replay asserts the resulting
set equality and inequality.

With a disposable Kiln checkout at the PR SHA above, set `evidence`
to the absolute path of this directory and run from the Kiln checkout:

```sh
images=$(mktemp -d)
cp "$evidence"/pre.cpp "$evidence"/post.cpp "$images"
sed 's/legacy/acme/g' "$images/pre.cpp" > "$images/all-moved.cpp"
clang++-19 -std=c++20 -fsyntax-only "$images/pre.cpp" "$images/post.cpp" "$images/all-moved.cpp"
cp "$evidence/kj1_split_signature.rs" crates/kiln_driver/tests/
KJ1_SPLIT_IMAGES="$images" CARGO_BUILD_JOBS=1 cargo test -p kiln_driver --test kj1_split_signature
```

A closed-set comparison in D-1 can use the prefix rule where an
independent correspondence justifies it for the encoded identities.
This split case needs a finer correspondence to certify the candidate.
