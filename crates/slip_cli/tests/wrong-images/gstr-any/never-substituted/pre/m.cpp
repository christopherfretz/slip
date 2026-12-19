void check(bool, const char *);
#define CHECK(e) check((e), #e)
#define NAME(x) #x
const int k = 2;
int f(int x) { return x + 1; }
void t() { CHECK(f(k)==3); }
const char *name() { return NAME(f); }
