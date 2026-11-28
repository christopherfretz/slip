09 §6.2 R6b (U2 interim), §11.3, §20 (WP-178 ruling 3): `legacy::manip` is an
overload set (U2), so M4-R3a's associated-set walk returns unknown; at global
scope `legacy::operator<<` is found by ADL alone (not ordinary lookup), so R6b's
unknown-set rule refuses `operator_unknown` with `pin none`.
Pre-image: `other::Out`; owned `legacy::Tag`, overloaded `legacy::manip`, and
`legacy::operator<<(other::Out, int (*)(Tag))`; global `other::Out{1} << legacy::manip`.
Expected refusal: `refuse(operator_unknown)` at `a.cpp:16:42` with `pin none`.
Fail-closed: the naive edit is correct here, but the walk cannot know it.
Hand repair: call `legacy::operator<<` explicitly or name one overload.
