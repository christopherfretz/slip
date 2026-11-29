// spec: §7.8 rule 6
// compile-error: slip-fragment[member-after-dot]
#include <slip/meta.h>

consteval void transform() {
  slip::code c;
  (void)slip::expression<"${x}.field">(c);
}
