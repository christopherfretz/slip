class Host;
namespace legacy {
struct Ally {
  static constexpr int read(Host h);
};
constexpr int peek(Host h);
}
class Host {
  int secret = 7;
  friend struct legacy::Ally;
  friend constexpr int legacy::peek(Host h);
};
namespace legacy {
constexpr int Ally::read(Host h) { return h.secret; }
constexpr int peek(Host h) { return h.secret; }
}
static_assert(legacy::Ally::read(Host{}) == 7);
static_assert(legacy::peek(Host{}) == 7);
