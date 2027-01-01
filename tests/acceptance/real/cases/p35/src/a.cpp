// p35: owned code in legacy::proj names the read-only legacy::vend relatively (vend::...), once with an
// enumerator and once with an object-like macro that expands to an enumerator.
#include "vend.h"
namespace legacy::proj {
inline int f() { return vend::real_id; }
inline int g() { return vend::ALIAS_ID; }
}  // namespace legacy::proj
int main() { return legacy::proj::f() + legacy::proj::g() == 3 ? 0 : 1; }
