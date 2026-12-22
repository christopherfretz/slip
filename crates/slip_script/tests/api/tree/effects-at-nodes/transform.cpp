// spec: §7.4 rule 3, §7.5 rule 2
// `report` at an expression, a statement or a clause goes to its extent, at a
// declaration to its name, at a node without an extent to no place.
// `expect_changed` takes a call; it refuses a statement, a clause and a
// declaration with `unsupported`, as an entity, and an expression only the
// tree gives while the host cannot tell which unit holds it.
#include <slip/meta.h>

using namespace slip;

consteval std::string outcome(info n) {
  try {
    expect_changed(n, "a test");
    return "expect_changed: returned";
  } catch (const error& e) {
    return e.code() == errc::unsupported ? "expect_changed: unsupported" : "expect_changed: another errc";
  }
}

consteval void transform() {
  for (syntax s : {syntax::call, syntax::binary, syntax::name, syntax::return_statement, syntax::attribute,
                   syntax::function_declaration, syntax::construction})
    for (info n : nodes_of(s)) report(n, severity::note, outcome(n));
}
