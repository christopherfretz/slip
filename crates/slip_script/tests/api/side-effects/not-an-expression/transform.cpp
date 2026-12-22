// spec: §6.9 rule 4
// `has_side_effects` takes an expression; anything else is `wrong_kind`.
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
  info f = lookup("f")[0];
  report(severity::note, "an entity: " + OUTCOME(has_side_effects(f)));
  report(severity::note, "a declaration: " + OUTCOME(has_side_effects(declarations_of(f)[0])));
  report(severity::note, "a reference: " + OUTCOME(has_side_effects(references_to(f)[0])));
  report(severity::note, "a type: " + OUTCOME(has_side_effects(type_of(f))));
  report(severity::note, "an expression: " + OUTCOME(has_side_effects(calls_to(f)[0])));
}
