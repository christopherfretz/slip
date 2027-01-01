// p36b: p36 with the using-directive at block scope.
#include "vend.h"
namespace legacy::proj::unit {
inline int h() { using namespace vend; return real_id; }
}  // namespace legacy::proj::unit
int main() { return legacy::proj::unit::h() == 1 ? 0 : 1; }
