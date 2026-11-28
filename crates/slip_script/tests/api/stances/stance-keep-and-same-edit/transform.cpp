// spec: §7.8 rule 6
// Same run `keep` + `replace` whose ranges share a byte: both orders make the
// later call throw `invalid_argument` with no effect, naming both ranges. Also
// checks that `keep` + identical `keep` collapses cleanly, and `keep` + `refuse`
// and `refuse` + `replace` in one run are allowed.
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

consteval bool names_two_ranges(const std::string& msg) {
  auto first = msg.find("t.cpp:");
  if (first == std::string::npos) return false;
  auto second = msg.find("t.cpp:", first + 6);
  return second != std::string::npos;
}

consteval void transform() {
  auto calls = calls_to(lookup("f")[0]);
  // Call 0: keep then overlapping replace -> replace throws invalid_argument, no edit recorded.
  auto a0 = arguments_as_written(calls[0]);
  keep(a0[0], "keep first");
  try {
    replace(extent_of(a0[0]), text("99"));
    report(severity::note, "keep-then-replace: returned");
  } catch (const error& e) {
    std::string msg = e.message();
    report(severity::note,
           "keep-then-replace: " + errc_name(e.code()) +
               (names_two_ranges(msg) ? " (names both ranges)" : " (missing ranges)"));
  }

  // Call 0 arg 1: replace then overlapping keep -> keep throws invalid_argument, no keep recorded.
  replace(extent_of(a0[1]), text("88"));
  try {
    keep(a0[1], "keep after replace");
    report(severity::note, "replace-then-keep: returned");
  } catch (const error& e) {
    std::string msg = e.message();
    report(severity::note,
           "replace-then-keep: " + errc_name(e.code()) +
               (names_two_ranges(msg) ? " (names both ranges)" : " (missing ranges)"));
  }

  // Call 1: identical keeps collapse; keep + refuse in one run is allowed.
  auto a1 = arguments_as_written(calls[1]);
  keep(a1[0], "reason b");
  keep(a1[0], "reason a");
  keep(a1[1], "keep and refuse");
  refuse(a1[1], "refused too");

  // Call 2: refuse + replace in one run is allowed.
  auto a2 = arguments_as_written(calls[2]);
  refuse(a2[0], "refuse before replace");
  replace(extent_of(a2[0]), text("77"));
}
