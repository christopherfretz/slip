extern "C" int printf(const char *, ...);
namespace legacy { template <class T> concept Small = sizeof(T) <= 4; }
int g();
int main() { printf("%d %d\n", legacy::Small<char> ? 5 : 0, g()); }
