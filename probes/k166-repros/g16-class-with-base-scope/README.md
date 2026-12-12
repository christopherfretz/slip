# Group 16: a name looked up from inside a class that has a base class

Rule: `--from legacy --to acme`, policy `stay legacy::User`, `stay legacy::Plain`.

`a.h` keeps `User` and `Plain` in `legacy` and moves `Ref` and `Base`, so the
unit's projection is `with_split_segments`. `User` derives from `Base`;
`Plain` has no base. Both member functions write `Ref` unqualified.

Seen (Kiln a3e1ff69e): in `User`, the base specifier `Base` (a.h+97..101) and
both `Ref` (a.h+106..109, +131..134) refused `NoEvidence` in
`with_split_segments`. Kiln's answer: the exact lookup's local-shadow proof
(`prove_no_local_shadow`) cannot clear the class scope, because the class has
a base class (`local_scope_clear` refuses any record with bases), so the
lookup returns `NsViewError::Unanswerable(User)`, which the session maps to
`NoEvidence` (the same name in `Plain` is certified).

Expected: `Ref` and `Base` respelled `acme::Ref` / `acme::Base` (or kept,
when the projection certifies it), with base members taken into account
rather than refused for having a base.

Lib/Support: in the 0dc1767a2 lib-support-slice round 1, 1082 of the 1098
`kiln_no_evidence` sites attributed (of 1172) are this shape (classes such as
`IEEEFloat`, `DoubleAPFloat`, `vfs::FileSystem` subclasses, `yaml` IO
classes, `ARMAttributeParser`, `BinaryByteStream`, `StringMapEntry`).
