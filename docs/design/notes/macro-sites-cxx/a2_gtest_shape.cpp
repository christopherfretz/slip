// The gtest shape: the argument is forwarded through plain uses, then used once
// as code and once under `#`. Editing the written name edits both landings; the
// code landing resolves as before, the string's text changes, and a constant
// computed from the string (its size) changes with it.
#include <cstring>
namespace L { namespace fs { inline int cur() { return 7; } } }
using namespace L;
#define ASSERT_(expr) if (expr) ; else return 9
#define PRED2_(fmt, v1, v2) ASSERT_(fmt(#v1, #v2, v1, v2))
#define EXPECT_PRED2(fmt, v1, v2) PRED2_(fmt, v1, v2)
#define EXPECT_EQ(v1, v2) EXPECT_PRED2(cmp, v1, v2)
static const char *seen;
static bool cmp(const char *a, const char *, int x, int y) { seen = a; return x == y; }
#define SIZE_OF_TEXT(x) sizeof(#x)
#ifdef EDITED
int main() { EXPECT_EQ(::L::fs::cur(), 7); char b[SIZE_OF_TEXT(::L::fs::cur)];
#else
int main() { EXPECT_EQ(fs::cur(), 7); char b[SIZE_OF_TEXT(fs::cur)];
#endif
  // exit 0: as before; +1: the string's text changed; +2: a type (an array bound) changed
  return (std::strcmp(seen, "fs::cur()") != 0) + 2 * (sizeof b != sizeof "fs::cur"); }
