namespace std { template<class R, class...> struct coroutine_traits { using promise_type = typename R::promise_type; }; template<class P = void> struct coroutine_handle { static coroutine_handle from_address(void*) noexcept; operator coroutine_handle<>() const noexcept; }; template<> struct coroutine_handle<void> { static coroutine_handle from_address(void*) noexcept; }; }
struct Aw { bool await_ready() noexcept; void await_suspend(std::coroutine_handle<>) noexcept; int await_resume() noexcept; };
struct Task { struct promise_type { Task get_return_object(); Aw initial_suspend(); Aw final_suspend() noexcept; void return_value(int); void unhandled_exception(); Aw yield_value(int); }; };
int g(int);
Task co(int i, Aw a) { int x = co_await a; co_await Aw{}; co_yield g(x); if (i) co_return g(1); for (int k = 0; k < 2; ++k) co_yield k; co_return 2; }
