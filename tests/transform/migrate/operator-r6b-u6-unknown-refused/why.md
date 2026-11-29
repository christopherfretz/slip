09 §6.2 R6b (U6 interim), §11.2, §11.3: an operand type nested deeper than the
walk's limit (64) returns an unknown associated set (U6); at global scope
`legacy::operator+` is found by ADL alone, so R6b refuses `operator_unknown`
with `pin none`.
Pre-image: `other::Deep<66, legacy::Tag>::type` (nested 66 levels deep > 64)
added with `+` at global scope calling `legacy::operator+`.
Expected refusal: `refuse(operator_unknown)` at `a.cpp:21:12` with `pin none`.
Fail-closed: the naive edit is correct here, but the walk cannot know it.
