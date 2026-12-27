#include "fwd.h"
namespace legacy { enum class E : int { a = 8 }; }
int legacy::keep(E e) { return (int)e; }
int main() { return legacy::keep(legacy::E::a); }

namespace legacy { int other() { return 1; } }
int zuse() { return legacy::other(); }
