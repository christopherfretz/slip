namespace legacy { namespace detail { int held() {return 1;} } }
using namespace legacy;
using namespace detail;
#define CAT0(a,b) a##b
#define CAT(a,b) CAT0(a,b)
namespace legacy { namespace detail {
struct S {};
int f(S) { return 1; }
} }
int CAT(marker_,__LINE__);
#define IDENT(x) x
int main() { return IDENT(detail::f(S{})) - 1 + marker_10; }
