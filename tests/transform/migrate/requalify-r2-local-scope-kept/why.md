09 §6.2 R2(0) (both halves of review 1 `s11`): names found in a local or class
scope are kept with no capture test and no side test.
Pre-image: read-only `acme::size` and `legacy::Base`; moved `Derived` overrides
virtual `f()` and calls `f()` in `via()`; moved `count()` has local `int size = 3`.
Post-image: `Base` becomes `legacy::Base` (R4), while `f()` and `size` stay
unqualified (R2(0)). Wrong edit: qualifying `f()` to `legacy::Base::f()` disables
virtual dispatch so `Leaf{}.via()` returns 1 instead of 4, failing `static_assert`.
