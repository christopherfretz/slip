void check(bool, const char *);
#define STR(x) #x
#define CHECK(e) check((e), STR(e))
const int k = 2;
int f(int x) { return x + 1; }
void t() { CHECK(f(k)==3); }
