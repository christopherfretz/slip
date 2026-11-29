// spec: §6.9 rule 1
// xfail: interim before KS5 (spec/api.md §6.9 rule 5): constant_value_of returns null where mode matters
// Run-time semantics: std::is_constant_evaluated() and
// __builtin_is_constant_evaluated() evaluate to false (never true).
#include <slip/meta.h>

using namespace slip;

consteval void show(value v, std::string_view label) {
  std::string out = std::string(label) + ": ";
  if (!v) {
    out += "null";
  } else if (is_boolean(v)) {
    out += as_boolean(v) ? "true" : "false";
  } else {
    out += "other";
  }
  report(severity::note, out);
}

consteval void transform() {
  auto calls = calls_to(lookup("sink")[0]);
  show(constant_value_of(arguments_as_written(calls[0])[0]), "std::is_constant_evaluated()");
  show(constant_value_of(arguments_as_written(calls[1])[0]), "__builtin_is_constant_evaluated()");
  show(constant_value_of(arguments_as_written(calls[2])[0]), "check()");
}
