// spec: §7.8 rule 5
// `keep` on a node with a null extent from a macro body lands on the outermost
// invocation's whole file range (tier 1, `macro` = that invocation); when no
// clean file invocation exists (here, a call spanning a directive), `keep`
// throws `refused` naming the tier's reason.
#include <slip/meta.h>

using namespace slip;

consteval std::string errc_name(errc c) {
  switch (c) {
    case errc::invalid_handle: return "invalid_handle";
    case errc::wrong_kind: return "wrong_kind";
    case errc::invalid_argument: return "invalid_argument";
    case errc::not_editable: return "not_editable";
    case errc::unsupported: return "unsupported";
    case errc::limit_exceeded: return "limit_exceeded";
    case errc::refused: return "refused";
  }
  return "unknown";
}

consteval void transform() {
  auto calls = calls_to(lookup("f")[0]);
  // Call 0 is inside WRAP(a)'s body: extent_of is null; keep lands on WRAP(a).
  report(severity::note,
         extent_of(calls[0]) ? "call0 extent: present" : "call0 extent: null");
  keep(calls[0], "protect macro invocation");

  // Call 1 spans a directive and is not from a macro: keep throws refused (directive).
  report(severity::note,
         extent_of(calls[1]) ? "call1 extent: present" : "call1 extent: null");
  try {
    keep(calls[1], "directive call");
    report(severity::note, "keep(directive): returned");
  } catch (const error& e) {
    bool names_reason = e.message().find("directive") != std::string::npos;
    report(severity::note,
           "keep(directive): " + errc_name(e.code()) +
               (names_reason ? " (directive)" : " (missing reason)"));
  }
}
