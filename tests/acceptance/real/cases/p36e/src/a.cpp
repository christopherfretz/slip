// p36e: p36, and owned code also forward-declares a read-only class of legacy::vend.
#include "vend.h"
namespace legacy::vend { struct Date; }
namespace legacy::proj::unit {
using namespace vend;
inline int h() { return real_id; }
}  // namespace legacy::proj::unit
int main() { return legacy::proj::unit::h() == 1 ? 0 : 1; }
