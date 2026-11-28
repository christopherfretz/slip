// spec: §7.8 rule 5
// compile-error: slip-fragment[free-identifier]
#include <slip/meta.h>

consteval void transform() {
  slip::code c;
  (void)slip::expression<"foo(${x})">(c);
}
