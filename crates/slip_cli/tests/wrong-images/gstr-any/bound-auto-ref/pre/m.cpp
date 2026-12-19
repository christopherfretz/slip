void check(bool, const char *);
#define CHECK(e) do { auto &r = #e; check((e), r); } while (0)
const int k = 2;
int f(int x) { return x + 1; }
void t() { CHECK(f(k)==3); }
