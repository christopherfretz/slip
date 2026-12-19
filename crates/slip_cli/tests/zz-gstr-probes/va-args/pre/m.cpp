void check(bool, const char *);
#define CHECK(...) check((__VA_ARGS__), #__VA_ARGS__)
const int k = 2;
int f(int x) { return x + 1; }
void t() { CHECK(f(k)==3); }
