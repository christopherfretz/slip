#pragma once
namespace neu {
class LiveVariables {
  int *Kills = new int[4]();

public:
  ~LiveVariables() { delete[] Kills; }
  int count() const { return Kills[0]; }
};
} // namespace neu
