#pragma once
namespace acme {
class Box {
  static constexpr int secret = 4;
  friend constexpr int probe(int);
public:
  static constexpr int v = 1;
};
}
