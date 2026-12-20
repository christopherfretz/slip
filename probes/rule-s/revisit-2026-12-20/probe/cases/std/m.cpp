#include <tuple>
#include <functional>
#include <variant>
#include <vector>
#include <string>
#include <memory>
#include <algorithm>
#include <ranges>
#include <optional>
#include <map>
namespace lib { int foo(int,int);
template <class U> int clean(U u) { std::vector<int> v{1, 2}; return foo(1, 2) + int(v.size()); }
template <class... T> int packed(T... t) { return foo(1, 2) + int(sizeof...(t)); }
}
int ua() { std::tuple<int, long> t{1, 2}; std::function<int(int)> f = [](int x) { return x; }; std::optional<std::string> o; std::map<int,int> m; m[1] = 2;
  auto p = std::make_unique<int>(3); std::variant<int, long> v{1};
  return lib::clean(1) + lib::packed(1, 2) + std::get<0>(t) + f(1) + int(o.has_value()) + *p + int(v.index()); }
