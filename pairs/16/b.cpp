int g(int);
namespace std { template <class R, class... A> struct coroutine_traits { using promise_type = typename R::promise_type; };
template <class P = void> struct coroutine_handle { static coroutine_handle from_address(void*); void* address(); static coroutine_handle from_promise(P&); operator coroutine_handle<>() const; };
template <> struct coroutine_handle<void> { static coroutine_handle from_address(void*); void* address(); }; }
struct sus { bool await_ready() noexcept { return true; } void await_suspend(std::coroutine_handle<>) noexcept {} void await_resume() noexcept {} };
struct T;
struct P1 { T get_return_object(); sus initial_suspend(); sus final_suspend() noexcept; void return_void(); void unhandled_exception(); };
struct P2 { T get_return_object(); sus initial_suspend(); sus final_suspend() noexcept; void return_void(); void unhandled_exception(); };
struct T { using promise_type = P1; };
template <> struct std::coroutine_traits<T, int> { using promise_type = P2; };
T f(int) { g(1); co_return; }
