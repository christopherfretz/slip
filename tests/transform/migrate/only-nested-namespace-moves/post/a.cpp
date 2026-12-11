namespace acme {
} namespace legacy { constexpr int base() { return 1; } } namespace acme {
namespace sys {
constexpr int f() { return ::legacy::base() + 1; }
struct Clock {
  static constexpr int tick = 3;
};
}
} namespace legacy { constexpr int user() { return ::acme::sys::f() + ::acme::sys::Clock::tick; } } namespace acme {
}
static_assert(legacy::base() == 1);
static_assert(acme::sys::f() == 2);
static_assert(legacy::user() == 5);
int main() { return 0; }
