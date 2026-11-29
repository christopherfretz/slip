namespace legacy {
struct M {
  unsigned long long v;
};
namespace literals {
constexpr M operator""_m(unsigned long long v) { return {v}; }
}
}
using namespace legacy::literals;
static_assert((5_m).v == 5);
