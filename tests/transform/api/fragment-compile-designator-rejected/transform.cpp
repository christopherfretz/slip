// spec: §7.8 rule 6
// compile-error: slip-fragment[designator]
#include <slip/meta.h>

consteval void transform() {
  (void)slip::expression<"{ .x = 1 }">();
}
