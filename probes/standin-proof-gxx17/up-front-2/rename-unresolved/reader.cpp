#include <system_error>

namespace example {
int old_name() { return 1; }
}

int read_category(const std::error_category &a, const std::error_category &b) {
  return a < b ? example::old_name() : 0;
}
