// p36: a using-directive at namespace scope in owned code names the read-only legacy::vend relatively.
#include "vend.h"
namespace legacy::proj::unit {
using namespace vend;
inline int h() { return real_id; }
}  // namespace legacy::proj::unit
int main() { return legacy::proj::unit::h() == 1 ? 0 : 1; }
