namespace acme {
} namespace legacy { constexpr int top() { return 1; } } namespace acme {
namespace sys {
}} namespace legacy { namespace sys { constexpr int keep() { return 2; } }} namespace acme { namespace sys {
constexpr int go() { return ::legacy::sys::keep() + ::legacy::top(); }
}
}
static_assert(legacy::top() == 1);
static_assert(legacy::sys::keep() == 2);
static_assert(acme::sys::go() == 3);
int main() { return 0; }
