#include "dep/dep.h"
namespace legacy {
class Host {
  int secret = 5;
  friend struct DepFriend;
public:
  static constexpr bool ok(struct DepFriend *p) { return p == nullptr; }
};
}
static_assert(legacy::DepFriend::get(legacy::Host{}) == 5);
static_assert(legacy::Host::ok(static_cast<legacy::DepFriend *>(nullptr)));
