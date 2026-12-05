// A renamed opening with directives between its members: nothing is cut, nothing is pasted.
namespace legacy {
#define LEGACY_HELPER(x) ((x) + 1)
#ifdef NDEBUG
constexpr int mode() { return 0; }
#else
constexpr int mode() { return 1; }
#endif
#include <stddef.h>
constexpr size_t n() { return LEGACY_HELPER(mode()); }
#undef LEGACY_HELPER
}
static_assert(legacy::n() == 2);
int main() {}
