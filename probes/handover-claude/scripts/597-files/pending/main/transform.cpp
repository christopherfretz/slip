// spec: §7.5 rule 2
#include <slip/meta.h>

using namespace slip;

consteval void loop(info e, std::string_view name) {
  try {
    for (info r : references_to(e)) {
      expect_changed(r, "the loop");
      report(r, severity::note, std::string(name) + ": declared");
    }
    report(severity::note, std::string(name) + ", every reference: completes");
  } catch (const error& x) {
    report(severity::note, std::string(name) + ", every reference: stopped");
  }
}

consteval void transform() {
  for (std::string_view name : {"a::i", "E", "X", "Y", "Z", "C", "tf", "S", "S2", "b::W", "b::f",
                                "C2", "S3"})
    loop(lookup(name)[0], name);
}
