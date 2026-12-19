void check(bool, char *);
#define CHECK(e) do { char arr[__builtin_strlen(#e) + 1]; check((e), arr); } while (0)
const int k = 2;
int f(int x) { return x + 1; }
void t() { CHECK(f(k)==3); }
