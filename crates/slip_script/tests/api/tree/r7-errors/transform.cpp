// spec: §6.9 rule 7
// Each function of the section throws `invalid_handle` for a null `info` and
// `wrong_kind` for an entity; a null `within` of `nodes_of` is the unit. A
// reference is no error.
#include <slip/meta.h>

using namespace slip;

template <class F> consteval std::string outcome(F f) {
  try {
    f();
    return "returned";
  } catch (const error& e) {
    return e.code() == errc::invalid_handle ? "invalid_handle"
           : e.code() == errc::wrong_kind   ? "wrong_kind"
                                            : "another errc";
  }
}

consteval void all(info i, const std::string& what) {
  auto say = [&](const char* f, const std::string& o) consteval {
    report(severity::note, what + ": " + f + ": " + o);
  };
  say("syntax_of", outcome([&] { syntax_of(i); }));
  say("part_of", outcome([&] { part_of(i); }));
  say("parent_node_of", outcome([&] { parent_node_of(i); }));
  say("children_of", outcome([&] { children_of(i); }));
  say("children_of a part", outcome([&] { children_of(i, part::body); }));
  say("child_of", outcome([&] { child_of(i, part::body); }));
  say("nodes_of within", outcome([&] { nodes_of(syntax::name, i); }));
  say("extent_of", outcome([&] { extent_of(i); }));
  say("is_editable", outcome([&] { is_editable(i); }));
}

consteval void transform() {
  info f = lookup("f")[0];
  all(info(), "null");
  all(f, "an entity");
  all(references_to(f)[0], "a reference");
}
