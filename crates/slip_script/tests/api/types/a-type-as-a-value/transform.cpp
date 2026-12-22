// spec: §5.1
// (and §6.2 rules 2 and 3)
// A type is an `info` of a sort of its own: none of the four sort
// predicates is true of it, and of the kind predicates only `is_type` is.
// The class it is an entity, not equal to the type. The other queries refuse
// it with `wrong_kind`; a report about it has no place.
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
  info v = lookup("v")[0];
  info t = type_of(v);
  if (is_entity(t) || is_declaration(t) || is_reference(t) || is_expression(t))
    report(severity::error, "a type is one of the four sorts");
  if (!is_type(t)) report(severity::error, "is_type is false of a type");
  if (is_namespace(t) || is_function(t) || is_variable(t) || is_template(t) || is_parameter(t) ||
      is_definition(t) || is_call(t))
    report(severity::error, "another predicate is true of a type");
  if (t == lookup("S")[0]) report(severity::error, "a type is equal to the class");
  if (t != type_of(v)) report(severity::error, "a type is not equal to itself");
  report(t, severity::note, display_string_of(t));
  report(severity::note, "identifier_of: " + OUTCOME(identifier_of(t)));
  report(severity::note, "parent_of: " + OUTCOME(parent_of(t)));
  report(severity::note, "parameters_of: " + OUTCOME(parameters_of(t)));
  report(severity::note, "declarations_of: " + OUTCOME(declarations_of(t)));
  report(severity::note, "references_to: " + OUTCOME(references_to(t)));
  report(severity::note, "referent_of: " + OUTCOME(referent_of(t)));
  report(severity::note, "name_range_of: " + OUTCOME(name_range_of(t)));
  report(severity::note, "extent_of: " + OUTCOME(extent_of(t)));
  report(severity::note, "lookup: " + OUTCOME(lookup(t, "x")));
  report(severity::note, "calls_to: " + OUTCOME(calls_to(t)));
  report(severity::note, "callee_of: " + OUTCOME(callee_of(t)));
  report(severity::note, "spell: " + OUTCOME(spell(t)));
  report(severity::note, "expect_changed: " + OUTCOME(expect_changed(t, "no")));
  report(severity::note, "expect_renamed: " + OUTCOME(expect_renamed(t, "x")));
}
