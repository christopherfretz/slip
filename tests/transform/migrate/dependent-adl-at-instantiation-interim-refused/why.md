09 §6.2 R9 (M4-R1a interim): before M4-R6 lands, a dependent call that needs
an edit (even one with an ADL instantiation callee) is refused `dependent`.
Pre-image: same as `dependent-adl-at-instantiation-refused`.
Expected refusal: `refuse(dependent)` at `a.cpp:5:10` pinning `legacy::call`.
Fail-closed: the interim walk cannot resolve dependent calls before M4-R6
(here qualifying `legacy::helper(x)` also breaks `call(ext::Ext{2})`).
