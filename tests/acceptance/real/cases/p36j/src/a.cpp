// p36j: p36 with a two-level relative name (using namespace vend::sub;).
#include "vend.h"
namespace legacy::proj::unit {
using namespace vend::sub;
inline int h() { return real_id; }
}  // namespace legacy::proj::unit
int main() { return legacy::proj::unit::h() == 1 ? 0 : 1; }
