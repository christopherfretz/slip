09 §5.3 `mixed_declaration`: a single declaration with multiple declarators that
declares both a stayer and a mover cannot be wrapped in place.
Pre-image: `constexpr int stayer = 1, mover = 2;` with `legacy::stayer` pinned
by S3 and `legacy::mover` moving.
Expected refusal: `refuse(mixed_declaration)` at `a.cpp:2:1` pinning the mover
declarator (`legacy::mover`).
