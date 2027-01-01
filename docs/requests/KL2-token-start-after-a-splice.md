# Kiln request KL2 — the written range of a name directly after a line splice holds the splice

- Filed by: WP-1073
- Read at Kiln `546ef857edc1` (Slip's pin)
- **Answered** by Kiln WP-6991, in the second of the two ways below; in Slip's pin since WP-1078. The text below is as
  it was filed.
- Kiln locations: `kiln_pp/src/record/written.rs`, `PpRecord::written_range` (`written_body`,
  `written_file`); the token's start comes from `kiln_lex/src/token.rs`, `Token::span`

## Minimal C++ repro

```cpp
#pragma once
namespace old_root { namespace app { namespace trace {
struct Sink {
    static Sink& the() { static Sink s; return s; }
    bool live() const { return true; }
    int out() const { return 0; }
    int put(int v) const { return v; }
};
} } }
#define TRACE_OUT \
if (old_root::app::trace::Sink::the().live()) \
old_root::app::trace::Sink::the().out()
int f() { TRACE_OUT; return 0; }
```

## Observed

`Token::span` begins at the backslash for a token that directly follows a line splice, "as in
clang" (its documentation). `WrittenRef::range.lo` and `PpRecord::written_range` keep that start.
The record as printed, for the first component of the name on each line (byte
offsets in this file):

| Name | place | `lo` | `hi` | length | bytes of the range |
|---|---|---|---|---|---|
| line 2, after `if (` | `Body`, token 2 | 279 | 287 | 8 | `old_root` |
| line 3, column 1 | `Body`, token 18 | **321** | 331 | **10** | `\`, newline, `old_root` |

Byte 321 is the backslash that ends line 2. The name starts at byte 323. The same holds with two splices (12 bytes),
with CR LF (11), with a blank after the backslash (11), for a leading `::`, in a macro's argument (`Arg`) and in the
file (`File`).

## Expected

The field that is wrong for an editing client is **`Written::lo`**: it should be the first byte of
the name, after the splices that stand before the span's first token. For line 3
above that is `lo` 323, `hi` 331, length 8.

`spec/pp.md`, "Written ranges", W1: "`Ok` means that replacing the bytes `[lo, hi)` replaces exactly
the span's tokens [...] and nothing else". Today the replacement removes the line splice too, and the
two physical lines become one.

**`Written::lo` alone is not enough: the start that the lexer gives has to agree with it.** Slip checks an edit by
lexing the text around it (`Tokens::splice_keeps_tokens`, `crates/slip_kiln/src/parse.rs`) and compares where each
token starts, from `Token::span`. A scratch copy of Kiln and Slip was tried, which is no part of this change:

| Changed in the scratch copy | The program above |
|---|---|
| `written_range` steps over the leading splices | a site now, and refused: the lexer's token still starts at 321 |
| that, and Slip's comparison takes the same step on each `Token::span.lo` | published, compiles, runs as before |

Two ways, and the choice is Kiln's:

1. `Token::span` starts at the first byte of the token, after the splices. The written range follows. This was not
   tried, and it leaves clang's convention.
2. `written_range` steps over the splices for `Place::File`, `Place::Arg` and `Place::Body`, `Token::span` stays, and
   `spec/lex.md` names the function that gives the first byte of a token for a client that compares the two. Kiln has
   the step: `kiln_lex::skip_line_splices`, used by `after_leading_splices` in `kiln_ast/src/ns_placement.rs` and by
   `qualified_name_gaps` in `kiln_driver/src/name_gaps.rs`. The trial's step passed `false` for trigraphs; the
   real one needs the unit's lexer options.

A splice *inside* the first token (`ol\` newline `d::x`) stays in the range: Slip refuses such a name
since its bytes are not its spelling.

## Impact in Slip

`Sites::body_token` and `Sites::name_token` (`crates/slip_kiln/src/sites.rs`) compare the bytes of
the range with the name's spelling. They differ by the splice, so the name is no site and is not
edited, and the image does not parse. Slip does not look for the backslash itself: only the front
end says where a token starts. When this lands, `splice_keeps_tokens` needs the same start (way 2), and the
`ignore` lines go in `crates/slip_cli/tests/migrate_run/wp1073_name_after_a_line_splice.rs`.
