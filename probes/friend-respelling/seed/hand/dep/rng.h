#pragma once
// An earlier library, read-only. Only Module may construct the class.
namespace legacy {
class Rng {
  explicit Rng(int s) : state(s) {}
  int state;
  friend class Module;

public:
  int next() { return state * 3; }
};
} // namespace legacy
