// spec: §7.8 rule 3
// compile-error: slip-fragment[list-fill]
#include <slip/meta.h>

consteval void transform() {
  slip::code c;
  (void)slip::expression<"${f}(${a:arguments})">(c, c);
}
