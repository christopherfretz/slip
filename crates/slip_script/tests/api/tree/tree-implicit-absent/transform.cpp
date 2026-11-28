// spec: §6.9 rule 1
// Written only: implicit conversions, materialised temporaries, default
// arguments, implicit conversion-function calls, implicit copy/default
// constructions and implicit `this` are NOT nodes.
#include <slip/meta.h>

using namespace slip;

constexpr std::string dec(std::size_t n) {
  if (n == 0) return "0";
  std::string s;
  for (; n > 0; n /= 10) s.insert(s.begin(), static_cast<char>('0' + (n % 10)));
  return s;
}

consteval void transform() {
  info f = declarations_of(lookup("f")[0])[0];

  // Zero cast nodes anywhere in the unit (only implicit conversions exist).
  report(severity::note, "casts=" + dec(nodes_of(syntax::cast).size()));

  // `double d = i;` -> initializer is `syntax::name` (`i`), no implicit cast.
  for (info v : nodes_of(syntax::variable_declaration, f)) {
    std::string nm = identifier_of(v);
    info init = child_of(v, part::initializer);
    if (nm == "d") {
      report(severity::note,
             std::string("d init=") +
                 (syntax_of(init) == syntax::name ? "name" : "other") + " " +
                 source_text_of(extent_of(init)));
    } else if (nm == "k") {
      report(severity::note,
             std::string("k init=") +
                 (syntax_of(init) == syntax::name ? "name" : "other") + " " +
                 source_text_of(extent_of(init)));
    } else if (nm == "empty") {
      report(severity::note, std::string("empty init=") + (init ? "some" : "null"));
    }
  }

  // `sink_double(i)` -> 1 argument (`i`, syntax::name), no default arg.
  // `sink_box(7)` -> 1 argument (`7`, syntax::literal), no implicit temp/ctor.
  for (info c : nodes_of(syntax::call, f)) {
    auto args = children_of(c, part::arguments);
    std::string cname = identifier_of(callee_of(c));
    info a0 = args[0];
    const char* s = syntax_of(a0) == syntax::name      ? "name"
                    : syntax_of(a0) == syntax::literal ? "literal"
                                                       : "other";
    report(severity::note,
           cname + " argc=" + dec(args.size()) + " arg0=" + s + " " +
               source_text_of(extent_of(a0)));
  }

  // `Box::read` -> `return v;` has no `this_expression` and no `member_access`.
  info rd = declarations_of(lookup("Box::read")[0])[0];
  report(severity::note,
         "read: this=" + dec(nodes_of(syntax::this_expression, rd).size()) +
             " member_access=" + dec(nodes_of(syntax::member_access, rd).size()) +
             " name=" + dec(nodes_of(syntax::name, rd).size()));
}
