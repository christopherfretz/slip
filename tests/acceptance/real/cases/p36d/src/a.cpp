// p36d: p36, and owned code also declares a new entity in the read-only namespace legacy::vend.
#include "vend.h"
namespace legacy::vend { struct Fwd; }
namespace legacy::proj::unit {
using namespace vend;
inline int h() { return real_id; }
}  // namespace legacy::proj::unit
int main() { return legacy::proj::unit::h() == 1 ? 0 : 1; }
