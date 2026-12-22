// spec: §6.9 rule 1
// Inside a template, `type_of` answers for the template as written: a type
// that names a template parameter is that type, and an expression whose type
// depends on one has a null type, never a guess. What does not depend on a
// parameter has its type. A function whose placeholder return type is never
// deduced has a null type too, and so has a variable declared `auto` from a
// dependent initialiser.
#include <slip/meta.h>

using namespace slip;

consteval void one(info x, std::string_view what) {
  info t = type_of(x);
  report(x, severity::note, std::string(what) + (t ? display_string_of(t) : "null"));
}

consteval void transform() {
  one(lookup("never")[0], "never: ");
  one(lookup("plain")[0], "plain: ");
  for (info p : parameters_of(lookup("pattern")[0])) one(p, "a parameter: ");
  for (info call : calls_to(lookup("g")[0]))
    for (info a : arguments_as_written(call)) one(a, "an argument: ");
}
