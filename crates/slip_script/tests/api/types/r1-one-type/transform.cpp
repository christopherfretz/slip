// spec: §6.9 rule 1, §6.4 rule 4
// Aliases are seen through: two types are equal exactly when they are the
// same type, however each was written; `const` is part of a type.
// `entity_of` of a type is the class or the enumeration it is, never an
// alias, whatever its `const`; an instantiated class is an entity of its
// own; null for any other type, a class template's with arguments that depend
// on a parameter among them (its own name inside it: `P::self`).
#include <slip/meta.h>

using namespace slip;

consteval info of(std::string_view name) { return type_of(lookup(name)[0]); }

consteval void same(std::string_view a, std::string_view b) {
  report(severity::note, std::string(a) + (of(a) == of(b) ? " and " : " differs from ") +
                             std::string(b) + (of(a) == of(b) ? " are of one type" : ""));
}

consteval void entity(std::string_view name) {
  info e = entity_of(of(name));
  report(severity::note, std::string(name) + ": " + (e ? display_string_of(e) : "null"));
}

consteval void transform() {
  for (std::string_view b : {"v2", "v3", "v4", "v5", "v10"}) same("v1", b);
  same("v4", "v5");
  same("v8", "v9");
  same("v7", "v8");
  same("W::x", "v11");
  for (std::string_view name : {"v1", "v4", "v6", "v7", "v9", "v10", "v11", "v12", "P::self"})
    entity(name);
  if (entity_of(of("v1")) != lookup("n::S")[0]) report(severity::error, "v1: not n::S");
  if (entity_of(of("v4")) != lookup("n::S")[0]) report(severity::error, "v4: not n::S");
  if (entity_of(of("v6")) != lookup("n::E")[0]) report(severity::error, "v6: not n::E");
}
