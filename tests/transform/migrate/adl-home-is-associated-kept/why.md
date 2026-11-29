09 §6.2 R6a (i): an ADL call is kept unqualified when `home(E)` equals the
post-image namespace of an associated class and neither (ii) nor (iii) fires.
Pre-image: owned `legacy::T` and `legacy::hook(T)` both move to `acme`; global
staying `call()` invokes `hook(t)` by ADL alone.
Post-image: `legacy::T` becomes `acme::T`, while `hook(t)` stays unqualified
because `home(hook) == home(T) == acme`. Wrong edit: qualifying `legacy::hook(t)`
fails to compile.
