#include <type_traits>
#include <utility>
#include <vector>
namespace llvm { struct raw_ostream { int n = 0; raw_ostream &operator<<(unsigned char) { n = 7; return *this; } }; }
