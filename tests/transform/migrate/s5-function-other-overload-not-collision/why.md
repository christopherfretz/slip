09 §4 S5 (review 1 MF4): functions are matched by key (name and signature),
so a different overload of the same name in `acme` is not a collision and the
mover relocates into `acme`.
Pre-image: read-only `acme::compute(double) == 2`; owned `legacy::compute(int) == x + 1`.
Post-image: `compute(int)` moves to `acme::compute(int)` alongside `compute(double)`.
Wrong edit: matching functions by name falsely pins `legacy::compute(int)`.
