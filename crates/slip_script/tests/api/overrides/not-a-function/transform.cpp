// spec: §6.9 rules 2 and 3
// `overrides_of` and `overriders_of` take a function. Anything else is
// `wrong_kind`: a function template (which is never virtual), a class, a data
// member, a declaration, a reference, an expression. A function that is no
// member overrides nothing.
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

consteval void both(std::string_view what, info x) {
  report(severity::note, std::string(what) + ": " + OUTCOME(overrides_of(x)) + ", " +
                             OUTCOME(overriders_of(x)));
}

consteval void transform() {
  info f = lookup("S::f")[0];
  both("a class", lookup("S")[0]);
  both("a data member", lookup("S::m")[0]);
  both("a function template", lookup("S::t")[0]);
  both("a declaration", declarations_of(f)[0]);
  both("a reference", references_to(f)[0]);
  both("a call", calls_to(f)[0]);
  both("a virtual function", f);
  info g = lookup("g")[0];
  both("a function", g);
  if (!overrides_of(g).empty() || !overriders_of(g).empty())
    report(severity::error, "g overrides or is overridden");
}
