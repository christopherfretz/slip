// spec: §6.9 rule 3
// `overriders_of` answers for the unit it is asked in: `Elsewhere`, a class
// this unit only declares, overrides `Base::f` in another unit, and is not
// in the answer.
#include <slip/meta.h>

using namespace slip;

consteval void transform() {
  for (info f : overriders_of(lookup("Base::f")[0]))
    report(f, severity::note, display_string_of(f));
}
