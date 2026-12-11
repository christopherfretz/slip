namespace legacy {
constexpr int top() { return 1; }
namespace sys {
constexpr int keep() { return 2; }
constexpr int go() { return keep() + top(); }
}
}
static_assert(legacy::top() == 1);
static_assert(legacy::sys::keep() == 2);
static_assert(legacy::sys::go() == 3);
int main() { return 0; }
