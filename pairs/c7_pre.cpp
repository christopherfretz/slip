namespace legacy { int f(const char*); }
void fail(const char*);
#define ASSERT(x) ((x) ? (void)0 : fail(#x))
void check() {
    ASSERT(legacy::f(R"(a\b"c)") == 0);
    ASSERT(legacy::f("q\"x\\y") == 0);
}
