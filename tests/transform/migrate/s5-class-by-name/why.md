09 §4 S5, §5.1 M4: non-function declarations (such as classes) collide by
name with any pre-existing declaration of that name in `acme` and stay in `legacy`.
Pre-image: read-only `acme::Widget { int b; }`; owned `legacy::Widget { int a; }`
and `legacy::other() == 5`.
Post-image: `Widget` stays in `legacy` (M4), `other()` moves to `acme`.
Wrong edit: moving `Widget` into `acme` fails to compile (redefinition).
