09 §6.2 R6b (Kiln WP-3722 interim), §16, §20 (WP-178 ruling 3): inside
`legacy::Box` (which declares a member `operator==`), `a == b` finds
`legacy::ops::operator==(other::P, other::P)` through `using namespace ops;`,
which the pin omits from the operator row; `legacy::ops` is neither on the chain
nor associated with `other::P`, so R6b refuses `operator_unknown` with `pin none`.
Pre-image: `other::P`; `legacy::ops::operator==`; `using namespace ops;` in
`legacy`; `legacy::Box` with member `operator==` and `check(a, b)` using `a == b`.
Expected refusal: `refuse(operator_unknown)` at `a.cpp:14:65` with `pin none`
(until the pin has Kiln WP-3722; verified once the directive is recorded).
Fail-closed: the naive edit is correct here, but the walk cannot know it.
