namespace acme { int f(); int f_v(); }
void fail(const char*);
#define M(x) ((x() + x##_v()) ? (void)0 : fail(#x))
void check() {
    using namespace acme;
    M(acme::f);
}
