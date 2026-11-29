09 §6.2 R9 (M4-R1a interim): before G-dep and M4-R6 land, a dependent call
that needs an edit in an uninstantiated template is refused `dependent`.
Pre-image: same as `dependent-uninstantiated-witness`.
Expected refusal: `refuse(dependent)` at `a.cpp:5:10` pinning `legacy::call`.
Fail-closed: the naive edit is correct here, but the walk cannot know it.
