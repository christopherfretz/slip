// spec: §7.2 rule 1
// The name of a declaration that is a declarative reference too (§6.5 rule 4):
// a class declared again, and an explicit specialisation of a function
// template and of a member. A sibling's spelling there is recorded as at any
// reference's name, with the entity's key, so it is checked; at the first
// declaration, which refers to nothing, it is an identifier with no key. An
// entity of another scope is refused with `invalid_argument` at each, though
// the name is the whole extent of a reference: `class ::m::Z;` declares
// nothing. At a using-declaration's extent the same entity is spelled with its
// qualifier.
#include <slip/meta.h>

using namespace slip;

consteval std::string num(unsigned long long n) {
  return n < 10 ? std::string(1, static_cast<char>('0' + n))
                : num(n / 10) + static_cast<char>('0' + n % 10);
}

consteval std::string errc_name(errc c) {
  switch (c) {
    case errc::invalid_handle: return "invalid_handle";
    case errc::wrong_kind: return "wrong_kind";
    case errc::invalid_argument: return "invalid_argument";
    case errc::not_editable: return "not_editable";
    case errc::unsupported: return "unsupported";
    case errc::limit_exceeded: return "limit_exceeded";
  }
  return "errc " + num(static_cast<unsigned>(c));
}

// What a call did: "returned", or the name of the errc it threw.
#define OUTCOME(...)                    \
  [&]() consteval -> std::string {      \
    try {                               \
      (void)(__VA_ARGS__);              \
      return "returned";                \
    } catch (const error& e) {          \
      return errc_name(e.code());       \
    }                                   \
  }()

consteval void note(std::string_view s) { report(severity::note, s); }

consteval info one(std::string_view name) { return lookup(name)[0]; }

consteval void transform() {
  for (info d : declarations_of(one("n::X"))) {
    note("sibling: " + OUTCOME(replace(name_range_of(d), spell(one("n::Y")))));
    note("other scope: " + OUTCOME(replace(name_range_of(d), spell(one("m::Z")))));
  }
  // The explicit specialisations: at the name of each declarative reference.
  for (info r : references_to(one("n::t")))
    note("t: " + OUTCOME(replace(name_range_of(r), spell(one("n::t2")))));
  for (info r : references_to(one("n::S::g"))) {
    note("g: " + OUTCOME(replace(name_range_of(r), spell(one("n::S::h")))));
    note("g, other scope: " + OUTCOME(replace(name_range_of(r), spell(one("n::t2")))));
  }
  for (info r : references_to(one("n::f")))
    note("using: " + OUTCOME(replace(extent_of(r), spell(one("m::k")))));
}
