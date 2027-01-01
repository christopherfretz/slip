// p35b: p35 without the macro (control).
#include "vend.h"
namespace legacy::proj {
inline int f() { return vend::real_id; }
inline int g() { return vend::other_id; }
}  // namespace legacy::proj
int main() { return legacy::proj::f() + legacy::proj::g() == 3 ? 0 : 1; }
