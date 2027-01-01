// p36f: p36d with a qualified name (vend::real_id) instead of a using-directive.
#include "vend.h"
namespace legacy::vend { struct Fwd; }
namespace legacy::proj::unit {
inline int h() { return vend::real_id; }
}  // namespace legacy::proj::unit
int main() { return legacy::proj::unit::h() == 1 ? 0 : 1; }
