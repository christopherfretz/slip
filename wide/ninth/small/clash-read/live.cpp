#include "live.h"
namespace legacy {
LiveVariables::~LiveVariables() { Impl = nullptr; }
bool LiveVariables::isLive() const { return Impl != nullptr; }
bool ask() {
  int I = 0;
  LiveVariables V(&I);
  return V.isLive();
}
} // namespace legacy
