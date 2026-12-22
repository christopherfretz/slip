# An explicit specialization written outside its namespace

`migrate run --from legacy --to acme` (ordinary driver, one translation unit,
no policy) ends with exit 3:

    slip: migrate run: internal error: 2 reported movers, 1 covered by final writes (1 distinct write subjects)

- `class/a.cpp`: `template <> struct legacy::V<int> {...};` at file scope.
- `function/a.cpp`: `template <> int legacy::tf<int>() {...}` at file scope.

Both programs compile and return 2. Observed at main 427657330.

Not checked, a guess from the message: the primary template and its explicit
specialization both count as movers, but the specialization stands in no
opening the patch writes; only its qualifier would change.
