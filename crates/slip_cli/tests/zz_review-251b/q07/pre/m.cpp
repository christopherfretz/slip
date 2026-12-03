int *p0 = new int;
#include <new>
#include <compare>
#include <typeinfo>
#include <initializer_list>
#include <coroutine>
using namespace std;
namespace legacy {
struct alignas(64) B { int x; };
B *mk() { return new B; }
void rm(B *b) { delete b; }
const char *nm() { return typeid(int).name(); }
bool lt(int a, int b) { return (a <=> b) < 0; }
int sum(initializer_list<int> l) { int s = 0; for (int i : l) s += i; return s; }
int s3() { return sum({1, 2, 3}); }
struct task { struct promise_type {
  task get_return_object() { return {}; }
  suspend_never initial_suspend() { return {}; }
  suspend_never final_suspend() noexcept { return {}; }
  void return_void() {} void unhandled_exception() {} }; };
task co() { co_return; }
}
