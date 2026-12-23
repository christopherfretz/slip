// std: c++20
#include "side.h"
// §2.4: a block-scope `using enum` writes the enumeration it names, so naming another one is a definite difference although no enumerator is used, in plain and in templated code.
namespace a { enum class E { x }; } namespace b { enum class E { x }; }
#ifdef B
namespace n = b;
#else
namespace n = a;
#endif
void plain() { using enum n::E; }
template<class T> void templated() { using enum n::E; }
