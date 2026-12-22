// spec: §6.9 rule 1
// `type_of` of a variable, a data member, a function, a function parameter
// and an enumerator is its declared type: a reference stays a reference, a
// placeholder is what it was deduced to be, an array has the bound some
// declaration of it gives. The type of a parameter is the one in the
// function's type: without its own `const`, a pointer for an array or a
// function. An unscoped and a scoped enumerator have their enumeration's.
#include <slip/meta.h>

using namespace slip;

consteval void one(info e, std::string_view name) {
  info t = type_of(e);
  report(e, severity::note, std::string(name) + ": " + (t ? display_string_of(t) : "null"));
}

consteval void transform() {
  for (std::string_view name :
       {"S::bits", "S::k", "S::r", "S::m", "S::s", "S::in", "e0", "F::f0", "i", "ri", "rr", "cv", "ub",
        "never", "after", "a", "da", "use", "p", "af"})
    one(lookup(name)[0], name);
  for (info x : parameters_of(lookup("p")[0])) one(x, identifier_of(x));
}
