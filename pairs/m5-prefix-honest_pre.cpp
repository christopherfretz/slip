namespace legacy { int f(); int g(); struct T {}; struct C { T m; }; }
void fail(const char*);
#define ASSERT(x) ((x) ? (void)0 : fail(#x))
#define F(y) y
#define S(x) #x
#define ASSERT2(x) ((x) ? (void)0 : fail(S(x)))
#define S1(a, b) (((a b)()) ? (void)0 : fail(#a))
void check() {
    S1(legacy::, f);
}
