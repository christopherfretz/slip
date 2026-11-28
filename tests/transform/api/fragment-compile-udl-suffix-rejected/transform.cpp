// spec: §7.8 rule 6
// compile-error: slip-fragment[udl-suffix]
#include <slip/meta.h>

consteval void transform() {
  (void)slip::expression<"1_km">();
}
