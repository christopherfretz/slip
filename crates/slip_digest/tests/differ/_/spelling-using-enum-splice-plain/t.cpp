// std: c++26
// args: -freflection
#include "side.h"
// §4.4 "Spellings", rule 11: a `using enum` whose operand is a splice, in code that is not templated: its operand can hold nothing instantiation-dependent, so the enumeration it names is compared and nothing is refused.
namespace a { enum class E { x }; } namespace b { enum class E { x }; }
#ifdef B
void plain() { using enum [: ^^b::E :]; }
#else
void plain() { using enum [: ^^a::E :]; }
#endif
