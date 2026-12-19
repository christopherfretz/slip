using fnp = int (*)(int);
void register_fn(const char *, fnp);
fnp lookup(const char *);
#define REG(fn) (fn, register_fn(#fn, &fn))
int f(int x) { return x + 1; }
void setup() { REG(f); }
int call() { return lookup("f")(2); }
