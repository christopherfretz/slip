namespace legacy { namespace detail { int held() {return 1;} } }
using namespace legacy;
using namespace detail;
#define VALUE 1
namespace legacy { namespace detail {
struct S {};
int f(S) { return VALUE; }
} }
#undef VALUE
#define VALUE 2
int after = VALUE;
int main() { return detail::f(S{}) - 1; }
