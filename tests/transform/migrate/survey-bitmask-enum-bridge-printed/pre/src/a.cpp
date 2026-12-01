#include "dep/bitmask.h"
namespace legacy {
enum class Mask : unsigned { Read = 1, Write = 2 };
}
legacy::Mask rw() { return legacy::Mask::Read | legacy::Mask::Write; }
