# A function that the rule does not see

Clang `Basic` stand-in, `clang` -> `llvm`, clang++ 19, C++17, level 19, libstdc++ 14.2.0-19, closed world, switch on.

**Seen.** Plan 4 is the first plan in which `clang::SourceLocation` stays with the rule asked. The rule holds `operator!=`, `<`, `>`, `<=`, `>=` of two `SourceLocation` and `scanSourceForDependencyDirectives`. It does not hold `operator==(const SourceLocation &, const SourceLocation &)`, which is declared the same way in the same file (`SourceLocation.h:189`). Judgments 9 and 10 then lose readers at `SourceLocation.h:194` (`LHS == RHS` in the body of the staying `operator!=`): `invalid operands to binary expression`. Plan 5 holds `operator==` by `lookup_apart`. So the cause costs one more plan and its judgments; it does not come back after that (judgments 11 and 12).

**Why, read from the rows in the store.** Every stored lookup fact of `SourceLocation.h` has a row of class 7 (`h_reach`) for each of the five operators that the rule held. For `operator==` there is no such row. There is one of class 1 (`h_op`) with the same single route (found by argument-dependent lookup through one bringer), at byte 16946, line 513: a use of the operator in the same file.

`LookupHoldsFact::from_rows` (`crates/slip_model/src/migrate.rs`) keeps one row for equal routes and holder, the one of the least class. A use that is found only by argument-dependent lookup has the same routes and no holder, so it takes the place of the reach row. `Physical::record` gives `reach_group` the rows of class `h_reach` only.

**What follows.** The rule misses a function when the file that declares it also has such a use of it. The port does not change `from_rows`. Nothing was cured here. How many other functions this touches in this corpus was not counted.
