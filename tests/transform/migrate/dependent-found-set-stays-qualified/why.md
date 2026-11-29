09 §6.2 R9, §12.3 G-dep: when a dependent call in a moving template has a
non-empty found set at definition whose members all stay (`legacy::helper`) and
no instantiation selects an ADL callee outside that set, R9 qualifies it by R4.
Pre-image: read-only `legacy::helper(T)`; owned `legacy::Mine` and `legacy::call(T)`
calling `helper(x)`.
Post-image: `helper(x)` becomes `legacy::helper(x)` (proved by G-dep).
Wrong edit: leaving `helper(x)` unqualified in `acme::call` fails to compile.
