09 §6.2 R9: when a dependent call's definition-context found set splits
across both sides (`legacy::helper(Dep)` stays, `legacy::helper(Mine)` moves) and
needs an edit, R9 refuses `dependent_split`.
Pre-image: `call` stays by S3 (`policy.txt`), so both R9 and §11.3 agree on pin
set `{legacy::helper(legacy::Mine)}`; `helper(x)` sees one stayer and one mover.
Expected refusal: `refuse(dependent_split)` at `a.cpp:11:10` pinning
`legacy::helper(legacy::Mine)`. Wrong edit: qualifying to either side breaks one call.
