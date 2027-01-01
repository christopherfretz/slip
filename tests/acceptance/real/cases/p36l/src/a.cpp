// p36l: p36j with nothing found through the using-directive (h() does not use legacy::vend).
#include "vend.h"
namespace legacy::proj::unit {
using namespace vend::sub;
inline int h() { return 1; }
}  // namespace legacy::proj::unit
int main() { return legacy::proj::unit::h() == 1 ? 0 : 1; }
