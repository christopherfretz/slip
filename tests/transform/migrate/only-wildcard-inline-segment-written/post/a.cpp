namespace acme {
inline namespace v1 {
namespace sys {
constexpr int f() { return 1; }
}
}
} namespace legacy { constexpr int g() { return ::acme::v1::sys::f() + 1; } } namespace acme {
}
static_assert(acme::v1::sys::f() == 1);
static_assert(legacy::g() == 2);
int main() { return 0; }
