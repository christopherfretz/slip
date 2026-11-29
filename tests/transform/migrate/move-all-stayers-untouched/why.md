09 §5.1 M2: an owned block whose every unit is a stayer in every observer, with
no uncovered range at member level, receives no edit at all.
Pre-image: `stay.h` contains an all-stayer block (`s()` pinned by S3); `a.cpp`
contains a separate mover block (`m()`).
Post-image: `stay.h` is byte-for-byte untouched (not in `post/`); only `a.cpp`
moves `m()` to `acme`. Wrong edit: renaming `stay.h`'s block breaks
`static_assert(legacy::s() == 1)`.
