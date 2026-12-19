void check(bool, const char (&)[8]);
void check(bool, ...);
#define CHECK(e) check((e), #e)
const int k = 2;
int f(int x) { return x + 1; }
void t() { CHECK(f(k)==3); }
