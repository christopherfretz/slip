namespace legacy { int f(); }
int cafe;
void fail(const char*);
#define ASSERT(x) ((x) ? (void)0 : fail(#x))
void check() {
    ASSERT(legacy::f() + ca\
fe+1 == 1);
}
