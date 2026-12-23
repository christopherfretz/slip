# When g++ takes a need that is inside an instantiated function body

A function body that an instantiation makes, and whose value or type is not needed at once, is made
at the end of the unit by g++. A variable it needs is then initialized after the ordinary ones, not
at the place where the body was needed. All values are the same at C++17, C++20 and C++23
(`TABLE.txt`). Exit status `a*16 + c*4 + X<int>::m`: 45 is before `a`, 30 between `a` and `c`, 27
after `c`.

- `place_<form>`: `y` needs `X<int>::m` through the form. g++ 45, the place of `y`: a direct need, a
  variable's initializer, a constexpr function that a constant expression or a variable's
  initializer needs, a lambda in either, a deduced return type, a default member initializer.
  g++ 27, the end of the unit: a function template, a member function, a constructor, a virtual
  function, a constexpr function called in an ordinary body, a variable whose initializer calls a
  function that is not constexpr.
- `same_gap_<form>__<candidate>`: the original has a need of the second kind. The image adds a
  dropped candidate in the same gap whose need is of the first kind. The place, the number of
  entries and their order are the same in both, and g++ changes. Wrong.
- `root_<form>__<shape>`: `y` queues the function before `a`, and the direct need `w` moves across
  `c` (`move`), or a dropped candidate adds one between `a` and `c` (`cand`). g++ takes the direct
  need. An entry with the place of `y` in both images hides it. `root_var__*` are right: a
  variable's initializer is taken where the variable is needed.
- `ifu_fn_root`: the queued function is named in a default argument that nothing uses, and two
  direct needs are exchanged. Wrong on both.
- `extern_*`: `extern template` and the definition in one unit. The place in g++ is neither the
  first need nor always the definition. `mv_def` is wrong, the others are right.
