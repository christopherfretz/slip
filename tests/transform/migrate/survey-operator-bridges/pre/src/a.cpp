#include "dep/ops.h"
namespace legacy {
enum class Flags : unsigned { A = 1, B = 2 };
}
legacy::Flags combine(legacy::Flags a, legacy::Flags b) {
    return a & b;
}
