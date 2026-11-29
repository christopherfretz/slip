namespace legacy { int f(); int g(); struct T {}; struct C { T m; }; }
void fail(const char*);
#define ASSERT(x) ((x) ? (void)0 : fail(#x))
#define F(y) y
#define S(x) #x
#define ASSERT2(x) ((x) ? (void)0 : fail(S(x)))
#define EQ(a, b) (((a) == (b)) ? (void)0 : (fail(#a), fail(#b)))
void check() {
    int (*p)() = nullptr;
    EQ(p,&legacy::f);
    EQ(legacy::f,p);
}
