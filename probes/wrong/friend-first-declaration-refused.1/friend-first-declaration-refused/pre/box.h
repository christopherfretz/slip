#pragma once
namespace acme {
class Box {
  static constexpr int secret = 4;
  friend constexpr int legacy::probe(int);
public:
  static constexpr int v = 1;
};
}
