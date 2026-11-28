#include "dep/dep.h"
namespace acme {
class Host {
  int secret = 5;
  friend struct legacy::DepFriend;
public:
  static constexpr bool ok(struct legacy::DepFriend *p) { return p == nullptr; }
};
}
static_assert(legacy::DepFriend::get(acme::Host{}) == 5);
static_assert(acme::Host::ok(static_cast<legacy::DepFriend *>(nullptr)));
