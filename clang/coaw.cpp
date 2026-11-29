namespace std {
template <class R, class... A> struct coroutine_traits { using promise_type = typename R::promise_type; };
template <class P = void> struct coroutine_handle {
  static coroutine_handle from_address(void*) noexcept { return {}; }
  void* address() const noexcept { return nullptr; }
};
}
struct sa { bool await_ready() noexcept { return true; } template <class H> void await_suspend(H) noexcept {} void await_resume() noexcept {} };
struct task { struct promise_type { task get_return_object() { return {}; } sa initial_suspend() noexcept { return {}; } sa final_suspend() noexcept { return {}; } void return_void() {} void unhandled_exception() {} }; };
namespace b { struct AwB { bool await_ready() { return true; } template <class H> void await_suspend(H) {} int await_resume() { return 1; } }; }
namespace d { struct Aw : b::AwB {}; }
#ifdef ADD
namespace b { struct Big { bool await_ready() { return true; } template <class H> void await_suspend(H) {} double await_resume() { return 1; } }; Big operator co_await(AwB) { return {}; } }
#endif
task co() { auto r = co_await d::Aw{};
#ifdef ADD
static_assert(sizeof(r) == 8);
#else
static_assert(sizeof(r) == 4);
#endif
}
