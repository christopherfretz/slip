09 §6.2 R2(0), §19 MF1 (review 1 `s11_scope_exempt`): names found in a local
or class scope bypass capture and side tests.
Pre-image: read-only `acme::size(int)` and `legacy::Base` (`constexpr virtual f()`);
owned `legacy::Derived : Base` calling `f()`, `legacy::count()` with local `size`,
and `Leaf : legacy::Derived` overriding `f() -> 4`.
Post-image: `Base` -> `legacy::Base`, while `f()` and `size` stay unqualified.
Wrong edit (`s11`'s naive `POST`): `legacy::Base::f()` returns 1 instead of 4.
