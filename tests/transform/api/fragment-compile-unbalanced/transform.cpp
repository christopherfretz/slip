// spec: §7.8 rule 4
// compile-error: slip-fragment[unbalanced]
#include <slip/meta.h>

consteval void transform() {
  slip::code c;
  (void)slip::expression<"(${a}">(c);
}
