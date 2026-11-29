// spec: §6.9 rule 4
// Every listing query of the API answers identically before and after a
// constant_value_of that instantiates a template and defines an implicit /
// defaulted member.
#include <slip/meta.h>

using namespace slip;

consteval std::string to_dec(std::size_t n) {
  if (n == 0) return "0";
  std::string rev;
  while (n > 0) {
    rev.push_back(static_cast<char>('0' + (n % 10)));
    n /= 10;
  }
  std::string out;
  for (std::size_t i = rev.size(); i > 0; --i) out.push_back(rev[i - 1]);
  return out;
}

consteval std::string snapshot_listings() {
  std::string s;
  auto record = [&](std::string_view label, const std::vector<info>& xs) consteval {
    s += std::string(label) + "=" + to_dec(xs.size()) + "[";
    for (info x : xs) {
      s += display_string_of(x);
      if (is_declaration(x)) {
        s += is_definition(x) ? "(def)" : "(decl)";
      }
      s += ";";
    }
    s += "]\n";
  };

  for (std::string_view name : {"leaf", "add1", "Box", "sink", "sink_b", "f"}) {
    auto es = lookup(name);
    record(std::string("lookup:") + std::string(name), es);
    for (info e : es) {
      record(std::string("decls:") + std::string(name), declarations_of(e));
      record(std::string("refs:") + std::string(name), references_to(e));
      if (is_function(e) || (is_template(e) && name == "add1")) {
        auto cs = calls_to(e);
        record(std::string("calls:") + std::string(name), cs);
        for (info c : cs) {
          record(std::string("args:") + std::string(name), arguments_as_written(c));
        }
      }
      if (is_function(e)) {
        record(std::string("params:") + std::string(name), parameters_of(e));
      }
    }
  }
  info box = lookup("Box")[0];
  record("lookup_in:Box:v", lookup(box, "v"));
  record("lookup_in:Box:tag", lookup(box, "tag"));
  return s;
}

consteval void say(bool b, std::string_view what) {
  report(severity::note, std::string(b ? "yes: " : "no: ") + std::string(what));
}

consteval void transform() {
  std::string before = snapshot_listings();

  // Trigger template instantiation of add1<int> and definition of defaulted
  // Box::operator== (and implicit special members).
  info sink_call = calls_to(lookup("sink")[0])[0];
  value v_add = constant_value_of(arguments_as_written(sink_call)[0]);
  info sink_b_call = calls_to(lookup("sink_b")[0])[0];
  value v_eq = constant_value_of(arguments_as_written(sink_b_call)[0]);

  say(is_integer(v_add) && as_integer(v_add) == 42, "add1(41) == 42");
  say(is_boolean(v_eq) && as_boolean(v_eq) == true, "Box{3} == Box{3} is true");

  std::string after = snapshot_listings();
  say(before == after, "every listing query identical before and after constant_value_of");
}
