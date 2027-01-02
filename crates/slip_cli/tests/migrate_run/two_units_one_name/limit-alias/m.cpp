extern "C" int printf(const char *, ...);
namespace legacy { using T = int; }
int g();
int main() { printf("%d %d\n", legacy::T(5), g()); }
