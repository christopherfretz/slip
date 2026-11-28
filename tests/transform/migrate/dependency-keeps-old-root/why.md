09 §2, §5.1 M1, §6.2 R2/R3/R4, §17.4 (`M4-R1a`): end-to-end operator pattern
where a read-only dependency keeps the old root (`legacy::Status`, `legacy::ok`)
while owned code across multiple translation units migrates to `acme`.
Pre-image: read-only `dep/dep.h`; owned `app.h`, `a.cpp`, `b.cpp` defining and
calling `legacy::Service` and `legacy::entry` alongside `legacy::Status`.
Post-image: `dep/dep.h` untouched; owned code moves to `acme` and qualifies
dependency uses `legacy::Status` / `legacy::ok` (R4). Wrong edit: leaving
`Status` or `ok` unqualified inside `acme::Service` fails to compile.
