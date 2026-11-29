09 §6.2 R6a (i), R2(b): when `how` is `Both`, a call is kept even if the
associated class stays (`legacy::Dep`), provided `E` and `ctx(p)` both move so
ordinary lookup on `ctx(p)`'s chain still finds `E`.
Pre-image: read-only `legacy::Dep`; owned `legacy::fn(Dep)` and `legacy::caller()`
both move (`how = Both`, not `Adl` alone, so S4 does not hold `fn`).
Post-image: `Dep` becomes `legacy::Dep`, while `fn(d)` stays unqualified (R6a (i)).
Wrong edit: qualifying `legacy::fn(d)` fails to compile.
