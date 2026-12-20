namespace legacy { inline int f(int) { return 1; } inline int f(long) { return 2; }
namespace detail { using ::legacy::f; inline int g() { return f(1L); } } }
int main() { return legacy::detail::g(); }
