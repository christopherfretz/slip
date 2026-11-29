#include "dep/dep.h"
namespace legacy {
class Box {
  int secret = 9;
  friend struct DepFriend;
};
}
static_assert(legacy::DepFriend::get(legacy::Box{}) == 9);
