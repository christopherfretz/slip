#pragma once
namespace std {
template <class R, class...>
struct coroutine_traits {
  using promise_type = typename R::promise_type;
};
template <class P = void>
struct coroutine_handle {
  static constexpr coroutine_handle from_address(void *) noexcept { return {}; }
  constexpr void *address() const noexcept { return nullptr; }
  constexpr operator coroutine_handle<void>() const noexcept { return {}; }
};
struct suspend_never {
  constexpr bool await_ready() const noexcept { return true; }
  void await_suspend(coroutine_handle<>) const noexcept {}
  constexpr void await_resume() const noexcept {}
};
}
namespace legacy {
struct DepAwaitable {
  int v;
};
}
