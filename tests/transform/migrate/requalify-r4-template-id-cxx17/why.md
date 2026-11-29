09 §6.2 R4, §6.3 (C++17 template-id hazard): a non-dependent function template
call `isa<S>(v)` in moved code must be qualified to `legacy::isa<S>(v)`; left
unqualified in C++17, `isa < S` fails even to parse as a template-id.
Pre-image: read-only `legacy::isa<T>(int)` (stays); owned `legacy::S` and
`legacy::check(int)` calling `isa<S>(v)`.
Post-image: `isa<S>(v)` becomes `legacy::isa<S>(v)` (R4), `S` kept (R2(b)).
Wrong edit: leaving `isa<S>(v)` unqualified fails to parse in C++17.
