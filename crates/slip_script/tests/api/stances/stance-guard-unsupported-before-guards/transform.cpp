// spec: §7.8 rule 2
// Only the default guard is accepted before API-F2: any non-default `guard` in
// `stance_options` throws `unsupported`, naming API-F2, with no effect.
#include <bit>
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
  info call = calls_to(lookup("f")[0])[0];
  guard non_default = std::bit_cast<guard>(1ull);
  try {
    keep(call, "guarded keep", {.when = non_default});
    report(severity::note, "keep(non-default guard): returned");
  } catch (const error& e) {
    bool names_f2 = e.message().find("API-F2") != std::string::npos;
    report(severity::note,
           "keep(non-default guard): " + errc_name(e.code()) +
               (names_f2 ? " (names API-F2)" : " (missing API-F2)"));
  }
  try {
    refuse(call, "guarded refuse", {.when = non_default});
    report(severity::note, "refuse(non-default guard): returned");
  } catch (const error& e) {
    bool names_f2 = e.message().find("API-F2") != std::string::npos;
    report(severity::note,
           "refuse(non-default guard): " + errc_name(e.code()) +
               (names_f2 ? " (names API-F2)" : " (missing API-F2)"));
  }
  // Default guard is accepted.
  keep(call, "default guard ok", {.when = guard{}});
}
