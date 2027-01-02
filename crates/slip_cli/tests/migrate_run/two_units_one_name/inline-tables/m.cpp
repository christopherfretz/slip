extern "C" int printf(const char *, ...);
static const int x5 = 5;
namespace legacy { inline const int *const tab[] = {&x5}; }
int g();
int main() { printf("%d %d\n", *legacy::tab[0], g()); }
