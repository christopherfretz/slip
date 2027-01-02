#pragma once
namespace legacy {
class LiveVariables {
public:
  explicit LiveVariables(void *I) : Impl(I) {}
  ~LiveVariables();
  bool isLive() const;

private:
  void *Impl;
};
} // namespace legacy
