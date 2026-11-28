// spec: §7.8 rule 2
// compile-error: slip-fragment[hole-count]
#include <slip/meta.h>

consteval void transform() {
  slip::code c;
  (void)slip::expression<"${a}">(c, c);
}
