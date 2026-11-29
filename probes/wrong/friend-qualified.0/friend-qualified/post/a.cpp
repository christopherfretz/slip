class Host;
namespace acme {
struct Ally {
  static constexpr int read(Host h);
};
constexpr int peek(Host h);
}
class Host {
  int secret = 7;
  friend struct legacy::Ally;
  friend constexpr int acme::peek(Host h);
};
namespace acme {
constexpr int Ally::read(Host h) { return h.secret; }
constexpr int peek(Host h) { return h.secret; }
}
static_assert(acme::Ally::read(Host{}) == 7);
static_assert(acme::peek(Host{}) == 7);
