#pragma once
namespace acme {
struct R {
  const int *p;
  operator const int *() const { return p; }
};
inline int one() { return 1; }
}
