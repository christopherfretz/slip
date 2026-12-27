"""uses.py: right programs that use a library template with a moved class (value 7 before and after)"""
S='#include <compare>\nnamespace legacy { struct S { int a; int b; bool operator==(const S&) const = default; auto operator<=>(const S&) const = default; }; struct P { int v; P(int x = 7) : v(x) { } virtual ~P() { } }; struct Q : P { using P::P; }; inline int f(const S& s) { return s.a + s.b; } enum class E { a, b }; }\n'
M='int main() { %s }\n'
def p(hs,b): return ('',''.join(f'#include <{h}>\n' for h in hs.split())+S+M%b)
P={
'vector':p('vector','std::vector<legacy::S> v; v.push_back({3, 4}); v.emplace_back(1, 2); return legacy::f(v[0]);'),
'vector-cmp':p('vector','std::vector<legacy::S> v{{3, 4}}, w = v; return v == w ? legacy::f(v[0]) : 50;'),
'sort':p('vector algorithm','std::vector<legacy::S> v{{5, 4}, {3, 4}}; std::sort(v.begin(), v.end()); return legacy::f(v[0]);'),
'find-if':p('vector algorithm','std::vector<legacy::S> v{{5, 4}, {3, 4}}; return legacy::f(*std::find_if(v.begin(), v.end(), [](const legacy::S& s) { return s.a == 3; }));'),
'ranges-sort':p('vector algorithm','std::vector<legacy::S> v{{5, 4}, {3, 4}}; std::ranges::sort(v, {}, &legacy::S::a); return legacy::f(v[0]);'),
'ranges-find':p('vector algorithm','std::vector<legacy::S> v{{5, 4}, {3, 4}}; return legacy::f(*std::ranges::find(v, 3, &legacy::S::a));'),
'views':p('vector ranges','std::vector<legacy::S> v{{5, 4}, {3, 4}}; int n = 0; for (auto& s : v | std::views::filter([](const legacy::S& s) { return s.a == 3; })) n += legacy::f(s); return n;'),
'transform':p('vector ranges','std::vector<legacy::S> v{{3, 4}}; int n = 0; for (int x : v | std::views::transform(legacy::f)) n += x; return n;'),
'map':p('map','std::map<legacy::S, legacy::S> m; m[{1, 2}] = {3, 4}; return legacy::f(m.at({1, 2}));'),
'set':p('set','std::set<legacy::S> m{{3, 4}}; return legacy::f(*m.begin());'),
'unique':p('memory','auto q = std::make_unique<legacy::Q>(7); std::unique_ptr<legacy::P> p = std::move(q); return p->v;'),
'shared':p('memory','std::shared_ptr<legacy::P> p = std::make_shared<legacy::Q>(7); auto q = std::dynamic_pointer_cast<legacy::Q>(p); return q->v;'),
'optional':p('optional','std::optional<legacy::S> o; o = legacy::S{3, 4}; return o == std::optional<legacy::S>({3, 4}) ? legacy::f(*o) : 50;'),
'variant':p('variant','std::variant<int, legacy::S> o = legacy::S{3, 4}; return std::visit([](auto& x) { if constexpr (sizeof(x) == 4) return 50; else return legacy::f(x); }, o);'),
'tuple':p('tuple','std::tuple<legacy::S, legacy::E> t{{3, 4}, legacy::E::a}; auto& [s, e] = t; return legacy::f(s);'),
'pair-cmp':p('utility','std::pair<legacy::S, int> a{{3, 4}, 1}, b = a; return a <= b ? legacy::f(a.first) : 50;'),
'function':p('functional','std::function<int(const legacy::S&)> g = legacy::f; return g({3, 4});'),
'any':p('any','std::any a = legacy::S{3, 4}; return legacy::f(std::any_cast<const legacy::S&>(a));'),
'array':p('array','std::array<legacy::S, 2> a{{{3, 4}, {1, 2}}}; return legacy::f(std::get<0>(a));'),
'deque-list':p('deque list','std::deque<legacy::S> a{{3, 4}}; std::list<legacy::S> b(a.begin(), a.end()); return legacy::f(b.front());'),
'span':p('span vector','std::vector<legacy::S> a{{3, 4}}; std::span<const legacy::S> s = a; return legacy::f(s[0]);'),
'stream':('','#include <sstream>\n'+S+'namespace legacy { inline std::ostream& operator<<(std::ostream& o, const S& s) { return o << s.a << s.b; } }\n'+M%'std::ostringstream o; o << legacy::S{3, 4}; return o.str() == "34" ? 7 : 50;'),
'hash':('','#include <unordered_map>\n'+S+'template <> struct std::hash<legacy::S> { std::size_t operator()(const legacy::S& s) const { return s.a; } };\n'+M%'std::unordered_map<legacy::S, int> m; m[{3, 4}] = 7; return m.at({3, 4});'),
'format':('','#include <format>\n'+S+'template <> struct std::formatter<legacy::S> : std::formatter<int> { auto format(const legacy::S& s, auto& c) const { return std::formatter<int>::format(s.a + s.b, c); } };\n'+M%'return std::format("{}", legacy::S{3, 4}) == "7" ? 7 : 50;'),
'expected':('','#if __cplusplus > 202002L\n#include <expected>\n#endif\n'+S+'#if __cplusplus > 202002L\n'+M%'std::expected<legacy::S, legacy::E> e = legacy::S{3, 4}; return e ? legacy::f(*e) : 50;'+'#else\n'+M%'return legacy::f({3, 4});'+'#endif\n'),
'swap':('','#include <utility>\n#include <vector>\n#include <algorithm>\n'+S+'namespace legacy { inline void swap(S& x, S& y) { S t = x; x = y; y = t; } }\n'+M%'std::vector<legacy::S> v{{5, 4}, {3, 4}}; std::reverse(v.begin(), v.end()); return legacy::f(v[0]);'),
}
