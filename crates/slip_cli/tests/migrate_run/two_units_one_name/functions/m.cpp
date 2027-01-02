extern "C" int printf(const char *, ...);
namespace legacy { inline int k() { return 5; } inline int (*kp())() { return &k; } }
int g();
int main() { printf("%d %d\n", legacy::kp()(), g()); }
