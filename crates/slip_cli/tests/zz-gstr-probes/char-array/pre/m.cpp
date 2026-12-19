void check(bool, const char *, unsigned long);
#define CHECK(e) do { const char buf[] = #e; check((e), buf, sizeof(buf)); } while (0)
const int k = 2;
int f(int x) { return x + 1; }
void t() { CHECK(f(k)==3); }
