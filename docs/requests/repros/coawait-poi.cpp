// Kiln repro (critical): WP-3717's note_dependent_oper gate drops the
// definition-context operator co_await lookup of a DependentCoawaitExpr
// whose operand is a pointer/scalar. The operator co_await argument is the
// await_transform / yield_value result ([expr.await]/3.2-3.3), not the operand.
// clang-19 -std=c++20 -fsyntax-only: 2 errors ("call to function 'operator
// co_await' that is neither visible in the template definition nor found by
// argument-dependent lookup"). Kiln fba458ceb: 0 errors (looks up at the POI).
// Kiln fba458ceb with the gate removed (oper.rs could_overload_operand check): 1+ errors, like clang.
namespace std {
template <class R, class... A> struct coroutine_traits { using promise_type = typename R::promise_type; };
template <class P = void> struct coroutine_handle {
  static coroutine_handle from_address(void *) noexcept; void *address() const noexcept;
  template <class Q> coroutine_handle(coroutine_handle<Q>) noexcept; coroutine_handle() noexcept; };
template <> struct coroutine_handle<void> {
  static coroutine_handle from_address(void *) noexcept; void *address() const noexcept;
  coroutine_handle() noexcept; template <class Q> coroutine_handle(coroutine_handle<Q>) noexcept; };
}
struct Never { bool await_ready() noexcept; void await_suspend(std::coroutine_handle<>) noexcept; void await_resume() noexcept; };
struct Aw  { bool await_ready() noexcept; void await_suspend(std::coroutine_handle<>) noexcept; int await_resume() noexcept; };
struct Aw2 { bool await_ready() noexcept; void await_suspend(std::coroutine_handle<>) noexcept; int await_resume() noexcept; };
template <class T> struct Task { struct promise_type {
  Task get_return_object(); Never initial_suspend() noexcept; Never final_suspend() noexcept;
  void return_void(); void unhandled_exception();
  Aw await_transform(int*); Aw yield_value(int); }; };
namespace lib {
template <class T> Task<T> aw(T* p) { int r = co_await p; (void)r; }  // operand T*: no set recorded
template <class T> Task<T> yl(T)    { int r = co_yield 0; (void)r; }  // operand int: no set recorded
Aw2 operator co_await(Aw);  // declared after the templates: not in the definition-context set
}
void use() { int x = 0; lib::aw(&x); lib::yl(0); }
