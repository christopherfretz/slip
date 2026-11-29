#include "dep/dep.h"
namespace acme {
inline std::suspend_never operator co_await(legacy::DepAwaitable) noexcept { return {}; }
struct Task {
  struct promise_type {
    Task get_return_object() noexcept { return {}; }
    std::suspend_never initial_suspend() noexcept { return {}; }
    std::suspend_never final_suspend() noexcept { return {}; }
    void return_void() noexcept {}
    void unhandled_exception() noexcept {}
  };
};
inline Task run(legacy::DepAwaitable d) {
  co_await d;
  co_return;
}
}
inline acme::Task driver() { return acme::run(legacy::DepAwaitable{1}); }
inline acme::Task stays(legacy::DepAwaitable d) {
  co_await d;
}
