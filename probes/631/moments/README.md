# The order of the needs, and more forms of a need

Same layout and standards as `../late`. Every program with a value in the last column of `TABLE.txt`
is accepted by verify today.

Two variables, first needed in one gap. Exit status 6 is `int` before `long`, 9 the other way:

- `mix_*`: one variable is instantiated at once (a const integer, or named by a `static_assert`), the
  other at the end of the unit. The image exchanges the two needs. The order in which the front end
  makes the definitions is the same in both images, and the places are in one gap. g++ takes the order
  of the needs. Wrong with g++.
- `rounds_*`: both variables are needed only in bodies that wait for the end of the unit, `int` through
  two functions. A dropped candidate that names the inner function puts it into the first round of
  the queue. clang keeps its order, g++ changes. The front end's queue changes its order too, so the
  two lists of definitions differ. Wrong with g++.
- `queue_*`: the same, but the list of definitions is equal. Through a function whose body calls a
  constexpr function, or uses a variable whose initializer calls a function, g++ needs one round more
  than clang and the front end. `*_added`: a dropped candidate names a function with a direct need.
  `*_moved`: such a function's use moves in one gap. `queue_root_only`: the candidate names the
  function that the initializer calls. Wrong with g++.
- `nondep_*`: the body of a function template that nothing instantiates names the variable, and no
  argument decides which. clang instantiates a const integer there, g++ does not. `nondep_same_gap` is
  wrong with clang (only the order of the definitions shows it), `nondep_gcc_moves` with g++ (only the
  order of the other needs shows it).

`unsure_after_late` (45, 30 and 27 as in `../late`): the first need is in the body of an instantiated
function, before `a`. A generic lambda has a second one, taken at once, and the image moves it across
`c`. There is no other need. Wrong with g++.

- `kind_*`: one need before `a` through the form, or an explicit instantiation of a function alone.
  g++ 45 is taken at once, 27 at the end of the unit. At once: a generic lambda with a deduced return
  type, an implicit or defaulted constructor of a class whose member has the need in its initializer, a
  default argument that the call uses, a noexcept-specifier. At the end: a generic lambda with a
  written return type or one that calls a function template, a conversion function (of a class template,
  or a template itself), an implicit constructor or destructor that calls an instantiated one of a
  member, and a function named by an explicit instantiation, wherever the directive is.
