// spec: §7.8 rule 1
// compile-error: slip-fragment[bad-kind]
#include <slip/meta.h>

consteval void transform() {
  slip::code c;
  (void)slip::expression<"${x:bogus}">(c);
}
