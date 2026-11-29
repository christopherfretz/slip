09 §5.1 M1, §6.2 R6c, R3: class-specific `operator new` and `operator delete`
chosen for a class are members and move with the class unit, so R6c keeps
`new`/`delete` expressions without refusal.
Pre-image: owned `legacy::PoolObj` with member `operator new`/`delete` and
`make_and_free()`; global caller using `new legacy::PoolObj` / `delete`.
Post-image: `PoolObj` and `make_and_free()` move to `acme` (M1); global
`new legacy::PoolObj` becomes `new acme::PoolObj` (R3) with R6c keeping both.
Wrong edit: refusing `new`/`delete` as `implicit_split`.
