namespace acme { struct X {}; int f(X); }
void fail(const char*);
#define ASSERT(x) ((x) ? (void)0 : fail(#x))
void check() {
    acme::X v;
    ASSERT(acme::f(v) == 0);
}
