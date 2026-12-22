// spec: §6.9 rule 1
// `type_of` of an expression is the type of the expression as written: what
// it has before the conversions its context makes (`conv(1)` passes an
// `int`, `by_int(s)` passes an `S`), and never a reference type: a name
// declared `int&` is an expression of type `int`, and so is a call of a
// function that returns `int&`.
#include <slip/meta.h>

using namespace slip;

consteval void transform() {
  for (std::string_view f : {"take", "conv", "by_int", "by_ref"})
    for (info call : calls_to(lookup(f)[0])) {
      report(call, severity::note, "the call: " + display_string_of(type_of(call)));
      for (info a : arguments_as_written(call)) {
        info t = type_of(a);
        report(a, severity::note, t ? display_string_of(t) : "null");
      }
    }
}
