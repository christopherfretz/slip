namespace acme { int f(const char*); }
void fail(const char*);
#define ASSERT(x) ((x) ? (void)0 : fail(#x))
void check() {
    ASSERT(acme::f(R"(a\b"c)") == 0);
    ASSERT(acme::f("q\"x\\y") == 0);
}
