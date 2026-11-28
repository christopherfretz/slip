09 §6.2 R9 (M4-R1a interim): before M4-R6 lands, a dependent call that needs
an edit (here with a split found set) is refused `dependent`.
Pre-image: same as `dependent-split-refused`.
Expected refusal: `refuse(dependent)` at `a.cpp:11:10` pinning
`legacy::helper(legacy::Mine)`.
Fail-closed: the interim walk cannot resolve dependent found sets before M4-R6
(here the naive edit also breaks one of the two overloads).
