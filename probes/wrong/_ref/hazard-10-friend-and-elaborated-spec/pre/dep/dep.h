#pragma once
namespace legacy {
struct DepFriend {
  template <class T>
  static constexpr int get(const T &t) {
    return t.secret;
  }
};
}
