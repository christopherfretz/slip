// Two overloads of `legacy::begin`. The call passes a lambda returning
// std::string, so `begin(const char *, ref<Meta()>)` is tried: its converting
// constructor's guard forms `std::is_convertible<std::string, Meta>` (it
// instantiates fine, value false), the enable_if fails, and overload
// resolution discards the candidate. `begin(const char *, ref<std::string()>)`
// is chosen.
#include <string>
#include <type_traits>
#include <utility>

namespace legacy {
struct Meta {
  int d;
};

template <class F> struct ref;
template <class R> struct ref<R()> {
  template <class C,
            class = std::enable_if_t<
                std::is_convertible<std::invoke_result_t<C &>, R>::value>>
  ref(C &&) {}
};

int begin(const char *, ref<std::string()>) { return 1; }
int begin(const char *, ref<Meta()>) { return 2; }

int scope() { return begin("x", [] { return std::string("detail"); }); }
} // namespace legacy

int main() { return legacy::scope() == 1 ? 0 : 1; }
