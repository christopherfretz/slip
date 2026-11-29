namespace acme { int f(); }
void fail(const char*);
#define ASSERT(x) ((x) ? (void)0 : fail(#x))
void check() {
    ASSERT(acme::f ()==0);
}
