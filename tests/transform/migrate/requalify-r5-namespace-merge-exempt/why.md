09 §6.2 R5 (namespace-merge exemption): a pre-existing namespace
`acme::detail` is recorded as `merge-only` and does not capture the namespace
component `detail` in `detail::x` when `legacy::detail` merges into `acme::detail`.
Pre-image: read-only `acme::detail::other == 9`; owned `legacy::detail::x == 1`
and `legacy::g()` returning `detail::x`.
Post-image: `detail::x` stays unqualified (`R2(a)` + R5 exemption). Wrong edit:
treating namespace `acme::detail` as a capture over-qualifies `acme::detail::x`.
