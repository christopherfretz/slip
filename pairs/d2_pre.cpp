namespace legacy { struct X {}; int f(X); }
void fail(const char*);
#define ASSERT(x) ((x) ? (void)0 : fail(#x))
void check() {
    legacy::X v;
    ASSERT(f(v) == 0);
}
