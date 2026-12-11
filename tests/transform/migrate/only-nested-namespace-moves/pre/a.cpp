namespace legacy {
constexpr int base() { return 1; }
namespace sys {
constexpr int f() { return base() + 1; }
struct Clock {
  static constexpr int tick = 3;
};
}
constexpr int user() { return sys::f() + sys::Clock::tick; }
}
static_assert(legacy::base() == 1);
static_assert(legacy::sys::f() == 2);
static_assert(legacy::user() == 5);
int main() { return 0; }
