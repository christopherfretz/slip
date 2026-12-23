# Bodies without a number, one program per position

Each folder has a right image (`right-pre.cpp` -> `right-post.cpp`) and a wrong one (`wrong-*`): the move of `shed` next to `depot::Crate` makes the call inside the lambda
choose another function (its value goes from 7 to 50). In `static-assert`, `default-argument` and `consteval-block` nothing that `g()` returns reads that value: there `g()` stays 7 although the call changed. `rule` declares the move. "Count" is the number of bodies without a number at that position in the front end's conformance programs (940 in all; WP-611, before its last merge of main).
"Main" is 48cf25e600; "here" is WP-611's branch before that merge. `slip verify`, Clang compatibility level 22 (the database names the compiler `clang++`). "Values" are `g()` from clang++ 19 / g++ 14: right before, right after, wrong before, wrong after; `x`: that compiler does not build it (consteval blocks: neither has them; the default member initialiser: a statement expression there is taken by the front end alone).

| position | count | standard | bodies without a number in the program | values | right on main | right here | wrong on main | wrong here |
|---|---|---|---|---|---|---|---|---|
| default-template-argument | 199 | C++20, 23 | 1 | 7/7, 7/7, 7/7, 50/50 | refused: operands/unwalked-local | refused: operands/unwalked-local | refused: changed, operands/unwalked-local | refused: changed, operands/unwalked-local |
| static-assert | 168 | C++17, 20, 23 | 2 | 7/7, 7/7, 7/7, 7/7 | refused: local/closure-owner | refused: local/closure-owner | refused: derived_changed, local/closure-owner | refused: derived_changed, local/closure-owner |
| requires | 159 | C++20, 23 | 1 | 7/7, 7/7, 7/7, 50/50 | refused: key/cycle, undeclared_local | refused: key/cycle, undeclared_local | refused: key/cycle, undeclared_local | refused: key/cycle, undeclared_local |
| function-type | 123 | C++20, 23 | 1 | 7/7, 7/7, 7/7, 50/50 | refused: key/cycle, undeclared_local | refused: key/cycle, undeclared_local | refused: key/cycle, undeclared_local | refused: key/cycle, undeclared_local |
| alias-template | 103 | C++20, 23 | 2 | 7/7, 7/7, 7/7, 50/50 | refused: undeclared_local | refused: undeclared_local | refused: undeclared_local | refused: undeclared_local |
| variable-type | 45 | C++20, 23 | 3 | 7/7, 7/7, 7/7, 50/50 | refused: undeclared_local | refused: undeclared_local | refused: undeclared_local | refused: undeclared_local |
| concept | 43 | C++20, 23 | 1 | 7/7, 7/7, 7/7, 50/50 | refused: undeclared_local | refused: undeclared_local | refused: changed, undeclared_local | refused: changed, undeclared_local |
| enumerator | 27 | C++17, 20, 23 | 1 | 7/7, 7/7, 7/7, 50/50 | refused: local/closure-owner | refused: local/closure-owner | refused: derived_changed, local/closure-owner | refused: derived_changed, local/closure-owner |
| specialisation-argument | 25 | C++20, 23 | 3 | x/7, x/7, x/7, x/50 | refused: local/closure-owner | refused: local/closure-owner | refused: derived_changed, local/closure-owner | refused: derived_changed, local/closure-owner |
| consteval-block | 23 | C++26 | 4 | x/x, x/x, x/x, x/x | refused: kiln/spec-row-miss, local/closure-owner | refused: kiln/spec-row-miss, local/closure-owner | refused: kiln/spec-row-miss, local/closure-owner | refused: kiln/spec-row-miss, local/closure-owner |
| default-argument | 8 | C++17, 20, 23 | 1 | 7/7, 7/7, 7/7, 7/7 | refused: undeclared_local | refused: undeclared_local | refused: derived_changed, undeclared_local | refused: derived_changed, undeclared_local |
| array-bound | 7 | C++17, 20, 23 | 1 | 7/7, 7/7, 7/7, 50/50 | verified | verified | refused: changed, derived_changed | refused: changed, derived_changed |
| template-argument | 6 | C++20, 23 | 1 | 7/7, 7/7, 7/7, 50/50 | refused: undeclared_local | refused: undeclared_local | refused: derived_changed, undeclared_local | refused: derived_changed, undeclared_local |
| default-member-initialiser | 2 | C++17, 20, 23 | 1 | x/x, x/x, x/x, x/x | refused: local/numbering | refused: local/numbering | refused: local/numbering | refused: local/numbering |
| base-clause | 2 | C++20, 23 | 2 | 7/x, 7/x, 7/x, 50/x | refused: local/closure-owner, operands/unclaimed-name | refused: local/closure-owner, operands/unclaimed-name | refused: local/closure-owner, operands/unclaimed-name | refused: local/closure-owner, operands/unclaimed-name |

Reading:

- In 14 of the 15 positions main and WP-611 refuse the right program for the same causes; at the array bound both verify it. In these programs a body without a number costs nothing against main.
- Neither verifies a wrong image.
- One form per position: this is not a claim about every program of that position.
