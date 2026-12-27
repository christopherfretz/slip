#include <utility>
#include <tuple>
#include <memory>
#include <optional>
#include <functional>
#include <map>
#include <string>
#include <variant>
#include <vector>
namespace dep { struct Ref { const char *p; unsigned long n; Ref(); Ref(const Ref &); }; struct Base { virtual ~Base(); }; }
namespace NS { struct Loc { unsigned id = 0; bool operator<(const Loc &o) const { return id < o.id; } bool operator==(const Loc &o) const { return id == o.id; } }; struct Kid : dep::Base {};
template <class T, typename T::type N> int nt(T) { return N; }
template <class T, std::enable_if_t<(sizeof(T) > 1), int> = 0> int en(T) { return 1; }
struct Ty { using type = int; }; }
int f() { std::pair<NS::Loc, dep::Ref> p; std::pair<NS::Loc, dep::Ref> q(p); std::tuple<NS::Loc, dep::Ref> t(p.first, p.second); std::optional<NS::Loc> o; o = p.first; std::unique_ptr<dep::Base> u = std::make_unique<NS::Kid>(); std::map<NS::Loc, std::string> m; m[p.first] = "a"; std::variant<int, NS::Loc> v = p.first; std::function<int(NS::Loc)> g = [](NS::Loc l) { return (int)l.id; }; std::vector<NS::Loc> w(3); w.emplace_back(p.first); std::shared_ptr<NS::Loc> s = std::make_shared<NS::Loc>();
return (o == p.first) + g(p.first) + (int)v.index() + NS::nt<NS::Ty, 4>(NS::Ty{}) + NS::en(3) + (int)w.size() + (s != nullptr); }
