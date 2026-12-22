#pragma once
namespace llvm {
class raw_ostream {
public:
  raw_ostream &operator<<(char C) { return *this; }
  raw_ostream &operator<<(unsigned char C) { return *this; }
};
}
