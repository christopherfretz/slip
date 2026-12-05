#include "side.h"
// std: c++20
// WP-218 fix round 2, MF-2 (review b Q3): the control of the `co_await`
// shapes. Side B adds functions that are not `operator co_await`, so the
// pattern's operator set and the result type do not change; only the added
// functions are reported. Shape S=2 of `.build/review-218/b/clang/coaw.cpp`.
#define S 2
namespace std {
template <class R, class... A> struct coroutine_traits { using promise_type = typename R::promise_type; };
template <class P = void> struct coroutine_handle {
  static coroutine_handle from_address(void *) noexcept; void *address() const noexcept;
  template <class Q> coroutine_handle(coroutine_handle<Q>) noexcept; coroutine_handle() noexcept;
};
template <> struct coroutine_handle<void> {
  static coroutine_handle from_address(void *) noexcept; void *address() const noexcept;
  coroutine_handle() noexcept; template <class Q> coroutine_handle(coroutine_handle<Q>) noexcept;
};
}
struct Never { bool await_ready() noexcept; void await_suspend(std::coroutine_handle<>) noexcept; void await_resume() noexcept; };
struct AwI { bool await_ready() noexcept; void await_suspend(std::coroutine_handle<>) noexcept; int await_resume() noexcept; };
struct AwL { bool await_ready() noexcept; void await_suspend(std::coroutine_handle<>) noexcept; long await_resume() noexcept; };
namespace o {
// A class awaitable on its own (int); an `operator co_await` for it in lib
// (definition context only, not associated) gives AwL (long).
struct X { bool await_ready() noexcept; void await_suspend(std::coroutine_handle<>) noexcept; int await_resume() noexcept; };
// A class with a member operator co_await (AwI); a better non-member gives AwL.
struct M { AwI operator co_await() const &; };
}
template <class T> struct Task { struct promise_type {
  Task get_return_object(); Never initial_suspend() noexcept; Never final_suspend() noexcept;
  void return_void(); void unhandled_exception();
  o::X await_transform(int *); template <class U> U &&await_transform(U &&u) { return static_cast<U &&>(u); }
  o::X yield_value(int); o::X yield_value(T *);
}; };
namespace lib {
#ifdef B
AwL not_co_await(o::X);
AwL not_co_await(o::M &&);
#define EXP long
#else
#define EXP int
#endif
#ifdef PROOF
#define CHK(r) static_assert(__is_same(decltype(r), EXP));
#else
#define CHK(r)
#endif
#if S == 1
template <class T> Task<T> f(T t) { auto r = co_await t; CHK(r) (void)r; }
#elif S == 2
template <class T> Task<T> f(T) { int *p = nullptr; auto r = co_await p; CHK(r) (void)r; }
#elif S == 3
template <class T> Task<T> f(T) { auto r = co_await o::M{}; CHK(r) (void)r; }
#elif S == 4
template <class T> Task<T> f(T) { auto r = co_yield 1; CHK(r) (void)r; }
#elif S == 5
template <class T> Task<T> f(T t) { auto r = co_yield &t; CHK(r) (void)r; }
#elif S == 6
template <class T> struct K { Task<T> m() { int *p = nullptr; auto r = co_await p; CHK(r) (void)r; } };
template <class T> Task<T> f(T) { return K<T>{}.m(); }
#elif S == 7
inline auto gl = [](auto t) -> Task<int> { auto r = co_await t; CHK(r) (void)r; };
template <class T> Task<int> f(T t) { return gl(t); }
#elif S == 8
template <class T> Task<T> f(T t) { auto r = co_await static_cast<T &&>(t); CHK(r) (void)r; }
#endif
}
void use() { lib::f(o::X{}); }
