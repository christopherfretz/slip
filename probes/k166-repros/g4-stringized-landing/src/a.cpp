void report(bool, const char *);
#define EXPECT_TRUE(c) report((c), #c)
namespace legacy { inline bool x = true; }
void check() { EXPECT_TRUE(legacy::x); }
