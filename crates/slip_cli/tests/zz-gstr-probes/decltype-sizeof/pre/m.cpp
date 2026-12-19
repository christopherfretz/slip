void check(bool, const char *, unsigned long);
#define CHECK(e) check((e), #e, sizeof(decltype(#e)))
const int k = 2;
int f(int x) { return x + 1; }
void t() { CHECK(f(k)==3); }
