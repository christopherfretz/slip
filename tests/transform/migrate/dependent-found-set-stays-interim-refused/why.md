09 §6.2 R9 (M4-R1a interim): until G-dep (M4-V2b) and M4-R6 land, every
dependent name that needs an edit is refused `dependent` with pin set `{ctx(p)}`
when the found set stays for a reason other than a pin.
Pre-image: same as `dependent-found-set-stays-qualified`.
Expected refusal: `refuse(dependent)` at `a.cpp:8:10` pinning `legacy::call`.
Fail-closed: the naive edit is correct here, but the walk cannot know it
(qualifying `legacy::helper(x)` before G-dep is unsupported by verify).
