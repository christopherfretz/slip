namespace std {
template <class R, class... A> struct coroutine_traits { using promise_type = typename R::promise_type; };
template <class P = void> struct coroutine_handle {
  static coroutine_handle from_address(void*) noexcept { return {}; }
  void* address() const noexcept { return nullptr; }
};
}
struct sa { bool await_ready() noexcept { return true; } template <class H> void await_suspend(H) noexcept {} void await_resume() noexcept {} };
namespace x { struct X { bool await_ready() { return true; } template <class H> void await_suspend(H) {} int await_resume() { return 1; } }; }
namespace d { struct Aw {}; }
struct task { struct promise_type { task get_return_object() { return {}; } sa initial_suspend() noexcept { return {}; } sa final_suspend() noexcept { return {}; } void return_void() {} void unhandled_exception() {}
  x::X await_transform(d::Aw) { return {}; } }; };
#if defined(ADDX) || defined(ADDD)
struct Big { bool await_ready() { return true; } template <class H> void await_suspend(H) {} double await_resume() { return 1; } };
#endif
#ifdef ADDX
namespace x { Big operator co_await(X) { return {}; } }
#endif
#ifdef ADDD
namespace d { Big operator co_await(Aw) { return {}; } }
#endif
task co() { auto r = co_await d::Aw{};
#ifdef ADDX
static_assert(sizeof(r) == 8, "x is associated");
#else
static_assert(sizeof(r) == 4, "d is not associated");
#endif
(void)r; }
