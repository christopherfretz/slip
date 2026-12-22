// spec: §6.9 rules 2 and 3
// The whole override set of a virtual function, collected from any member of
// it by a function of the transform's own, with shipped names only: every
// function that must be renamed or change its signature together. The set has
// four levels, a diamond, covariant return types and a class with two bases,
// through which a function of another hierarchy joins it; it is the same from
// each of its members. A function that only hides one is a set of its own.
#include <slip/meta.h>

using namespace slip;

consteval bool holds(const std::vector<info>& set, info x) {
  for (info y : set)
    if (y == x) return true;
  return false;
}

consteval std::vector<info> override_set(info f) {
  std::vector<info> set = {f};
  for (unsigned long i = 0; i != set.size(); ++i) {
    info x = set[i];
    for (info y : overrides_of(x))
      if (!holds(set, y)) set.push_back(y);
    for (info y : overriders_of(x))
      if (!holds(set, y)) set.push_back(y);
  }
  return set;
}

consteval bool equal(const std::vector<info>& a, const std::vector<info>& b) {
  for (info x : a)
    if (!holds(b, x)) return false;
  return a.size() == b.size();
}

consteval void show(info f, std::string_view what) {
  std::vector<info> set = override_set(f);
  for (info x : set) {
    report(x, severity::note, std::string(what) + ": " + display_string_of(x));
    if (!equal(set, override_set(x))) report(x, severity::error, "the set differs from here");
  }
}

consteval void transform() {
  show(lookup("Left::clone")[0], "Left::clone");
  show(lookup("Other::clone")[0], "Other::clone");
  show(lookup("Hides::clone")[0], "Hides::clone");
  for (info f : overriders_of(lookup("Shape::clone")[0]))
    if (!is_function(f)) report(f, severity::error, "not a function");
}
