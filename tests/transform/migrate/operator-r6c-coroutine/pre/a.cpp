#include "dep/dep.h"
namespace legacy {
inline std::suspend_never operator co_await(DepAwaitable) noexcept { return {}; }
struct Task {
  struct promise_type {
    Task get_return_object() noexcept { return {}; }
    std::suspend_never initial_suspend() noexcept { return {}; }
    std::suspend_never final_suspend() noexcept { return {}; }
    void return_void() noexcept {}
    void unhandled_exception() noexcept {}
  };
};
inline Task run(DepAwaitable d) {
  co_await d;
  co_return;
}
}
inline legacy::Task driver() { return legacy::run(legacy::DepAwaitable{1}); }
inline legacy::Task stays(legacy::DepAwaitable d) {
  co_await d;
}
