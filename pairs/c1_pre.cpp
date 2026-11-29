namespace legacy { int f(int, int); }
void fail(const char*);
#define ASSERT(...) ((__VA_ARGS__) ? (void)0 : fail(#__VA_ARGS__))
void check() {
    ASSERT(legacy::f(1, 2) == 0);
    ASSERT(0, legacy::f(1, 2) == 0);
}
