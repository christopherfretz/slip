void check(bool, const char *);
#define STR(x) #x
#define CHECK(e) check((e), STR(e))
#define CALL f(k)==3
const int k = 2;
int f(int x) { return x + 1; }
void w() { CHECK(CALL); }
