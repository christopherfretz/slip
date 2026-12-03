#include "side.h"
// WP-241 FR1 (Kiln WP-4018 variant, the implementer's probe of mutant M8): a friend specialisation whose prototype parameter holds a lambda in `sizeof`, whose body names `X` (`n::X` on side A, `::X` on side B; clang 19 accepts both). The closure is not a parameter the friend owns: the friend's operand unit cannot account its owner and is indeterminate (fail-closed), and the befriending class's operand unit reports the change (`derived-changed n::FL::<operands>`, T5).
struct X { int b; };
namespace n {
#ifndef B
struct X { int a; };
#endif
template <class T> void ftn(T) {}
struct FL { friend void ftn<>(int (*)[sizeof([] { return X{}; }())]); };
}
