void check(bool, const char *);
#define CHECK(e) check((e), #e)
const int k = 2;
int f(int x) { return x + 1; }
void t() { CHECK(f(k)==3); }
namespace n {
int f(int x) { return x + 2; }
void h() { CHECK(f(k)==4); }
}
