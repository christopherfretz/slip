#include "cfg/config.h"
#include <algorithm>
namespace legacy {
int checksum(const Settings &s) {
    int n = 0;
    for (const auto &x : s) n = n * 31 + other::util::clamp(x.value) + static_cast<int>(x.key.size()) + static_cast<int>(sizeof(x.unit));
    return n;
}
}  // namespace legacy
