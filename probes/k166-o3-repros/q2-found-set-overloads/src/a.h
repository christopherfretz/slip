#pragma once
namespace legacy {
inline bool mask(unsigned long v) { return v != 0; }
inline bool mask(unsigned long v, unsigned &i) { i = 0; return mask(v); }
struct Keep {
  unsigned long v = 1;
  bool m() const { return mask(v); }
};
}
