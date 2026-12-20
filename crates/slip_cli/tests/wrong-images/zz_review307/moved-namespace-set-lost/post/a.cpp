namespace legacy { inline int f(long) { return 2; } }
namespace acme { inline int f(int) { return 1; }
namespace detail { using ::acme::f; inline int g() { return f(1L); } } }
int main() { return acme::detail::g(); }
