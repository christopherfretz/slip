extern "C" int printf(const char *, ...);
namespace legacy { inline int k() { return 5; } inline int (*kp())() { return &k; } }
namespace legacy { inline int j() { return 6; } inline int (*jp())() { return &j; } }
int g();
int h();
int main() { printf("%d %d %d %d\n", legacy::kp()(), g(), legacy::jp()(), h()); }
