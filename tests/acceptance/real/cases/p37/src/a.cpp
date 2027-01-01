// p37: a function template of legacy::proj calls legacy's read-only swab unqualified, with a dependent argument.
#include "vend.h"
namespace legacy::proj {
template <class T> T rank(T v) { return swab(v); }
}  // namespace legacy::proj
int main() { return legacy::proj::rank(1) == 1 ? 0 : 1; }
