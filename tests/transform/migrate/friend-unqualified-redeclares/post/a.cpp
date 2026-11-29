#include "dep/dep.h"
namespace acme {
class Box {
  int secret = 9;
  friend struct legacy::DepFriend;
};
}
static_assert(legacy::DepFriend::get(acme::Box{}) == 9);
