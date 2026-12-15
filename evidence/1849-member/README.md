# Kiln -1849 member declaration replay

This branch adds only this fixture to Slip -231 checks head
`51e43a2e56939f5c062d2d2f68e5786a7c1c18d1` on Kiln `1a732aeca`.
Run from the checkout root with clang++-19 and Python 3 available.
Use a fresh output directory for each run.

```sh
git submodule update --init kiln
cargo build --locked -p slip_cli
SLIP="${CARGO_TARGET_DIR:-$PWD/target}/debug/slip" bash evidence/1849-member/replay.sh "$PWD/out-1849"
```

The script writes the one-command DB, runs the closed-world migration,
compiles and runs the pre-image and overlay, then parses and verifies
against the declared edits. It uses C++20, no defines, one owned directory,
and a single stay rule for `legacy::yaml::held`.

## Control

Strict Verify and both programs pass. One of four owned entities moves.
`extra()` moves and `held()` stays by policy. At bytes [213,231) of
`t.cc`, `declarator_placement_unknown` pins both the primary
`ScalarTraits` and the explicit specialization `ScalarTraits<int>`.
The out-of-line member belongs to the latter entity.

## Kiln question

In the retained split session, `projected_ref_owner` succeeds on the
class qualifier. Asking `respell_member_declarator_admissible` on the
terminal with one replaced component, that target and `Unrooted` gives
`MemberSpecialization`. Can Kiln certify prefix `acme::yaml` while keeping
`ScalarTraits<int>::f` and its body bound to the moved specialization?
With that certificate the desired outcome is three movers, one policy stay,
both programs exiting zero and strict Verify.
