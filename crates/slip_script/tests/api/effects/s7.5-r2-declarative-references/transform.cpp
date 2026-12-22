// spec: §7.5 rule 2
// `expect_changed` at a declarative reference (§6.5 rule 4). Each block of
// the subject has one, and, but for the concepts, a use of the same entity.
// It is refused with `unsupported` at nine: in a using-directive, a
// using-enum-declaration, a friend declaration that names a member and a
// `static_assert`, whose units are keyed by content; and at a class declared
// again, by a friend declaration too, an explicit instantiation of a function
// and of a class, and an explicit specialisation of a class that is not
// defined there, for which no one unit is established. It is recorded in a
// using-declaration (`b::W`, `b::f`), at a concept that constrains a parameter
// (`C2`), at an explicit specialisation that defines the class (`S3`), and at
// every use. So a transform that declares every reference it is given is
// stopped at the nine, and one that leaves out the declarative ones is not. The
// message of the error says both: what the reference is (`kind` below), and
// that `is_declarative` tells it from a use.
#include <slip/meta.h>

using namespace slip;

struct place {
  std::string_view name;  // of the entity
  std::string_view kind;  // of its declarative reference
};

// Each reference to `e`, and what `expect_changed` does at it.
consteval void each(info e, place p) {
  for (info r : references_to(e)) {
    std::string what = (is_declarative(r) ? "names " : "uses ") + std::string(p.name);
    try {
      expect_changed(r, "the loop");
      report(r, severity::note, what + ": declared");
    } catch (const error& x) {
      std::string said = x.message();
      what += x.code() == errc::unsupported ? ": unsupported" : ": another error";
      what += said.contains(p.kind) ? ", names its kind" : ", no kind";
      what += said.contains("is_declarative(r)") ? " and the way out" : ", no way out";
      report(r, severity::note, what);
    }
  }
}

// Whether a loop over the references of `e` comes to its end: over every one,
// or, with `uses_only`, past the declarative ones.
consteval void loop(info e, std::string_view name, bool uses_only) {
  std::string said = std::string(name) + (uses_only ? ", uses only: " : ", every reference: ");
  try {
    for (info r : references_to(e))
      if (!uses_only || !is_declarative(r)) expect_changed(r, "the loop");
    report(severity::note, said + "completes");
  } catch (const error& x) {
    report(severity::note,
           said + (x.code() == errc::unsupported ? "stopped, unsupported" : "stopped, another"));
  }
}

consteval void transform() {
  for (place p : {place{"a::i", "a using-directive"}, place{"E", "a using-enum-declaration"},
                  place{"X", "declared again"}, place{"Y", "by a friend declaration"},
                  place{"Z", "a qualifier"}, place{"C", "a concept name"},
                  place{"tf", "an explicit instantiation"}, place{"S", "an explicit instantiation"},
                  place{"S2", "an explicit specialisation"}, place{"b::W", ""}, place{"b::f", ""},
                  place{"C2", ""}, place{"S3", ""}}) {
    info e = lookup(p.name)[0];
    each(e, p);
    loop(e, p.name, false);
    loop(e, p.name, true);
  }
}
