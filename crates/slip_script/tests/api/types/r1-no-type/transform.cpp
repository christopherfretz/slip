// spec: §6.9 rule 1
// What has no type is refused with `wrong_kind`: a namespace, a class, an
// alias, an enumeration, a template, a concept, a declaration, a reference,
// and a type.
#include <slip/meta.h>

using namespace slip;

consteval std::string outcome(errc c) {
  return c == errc::wrong_kind ? "wrong_kind" : "another errc";
}

// What a call did: "returned", or the errc it threw.
#define OUTCOME(...)                    \
  [&]() consteval -> std::string {      \
    try {                               \
      (void)(__VA_ARGS__);              \
      return "returned";                \
    } catch (const error& e) {          \
      return outcome(e.code());         \
    }                                   \
  }()

consteval void transform() {
  for (std::string_view name : {"n", "S", "A", "E", "ft", "CT", "vt", "C"})
    report(severity::note, std::string(name) + ": " + OUTCOME(type_of(lookup(name)[0])));
  info v = lookup("v")[0];
  report(severity::note, "a declaration: " + OUTCOME(type_of(declarations_of(v)[0])));
  report(severity::note, "a reference: " + OUTCOME(type_of(references_to(v)[0])));
  report(severity::note, "a type: " + OUTCOME(type_of(type_of(v))));
  report(severity::note, "a variable: " + OUTCOME(type_of(v)));
}
