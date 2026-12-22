// spec: §6.9 rule 4
// `has_side_effects` of each argument, the ones without first. An operand
// that is not evaluated and the body of a lambda that is only defined do not
// count. A function call does, a constexpr function's too, unless the function
// is declared `const` or `pure` with an attribute; so do a read of a volatile
// object, an assignment inside a comma, `new`; and what passing the argument
// does: the copy into a parameter by value, and a conversion function's call,
// although the argument as written only names `c`.
#include <slip/meta.h>

using namespace slip;

consteval void transform() {
  for (std::string_view name : {"take", "take_plain", "take_ref", "take_any", "take_copied"})
    for (info call : calls_to(lookup(name)[0])) {
      info x = arguments_as_written(call)[0];
      report(x, severity::note, has_side_effects(x) ? "may have side effects" : "none");
      if (!has_side_effects(call)) report(call, severity::error, "a call has none");
    }
}
