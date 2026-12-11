namespace legacy {
inline namespace v1 {
namespace sys {
constexpr int f() { return 1; }
}
}
constexpr int g() { return v1::sys::f() + 1; }
}
static_assert(legacy::v1::sys::f() == 1);
static_assert(legacy::g() == 2);
int main() { return 0; }
