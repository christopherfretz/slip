template <unsigned long N> void check(bool, const char (&)[N]) {}
#define CHECK(e) check((e), #e)
const int k = 2;
int f(int x) { return x + 1; }
void t() { CHECK(f(k)==3); }
