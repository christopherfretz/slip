#pragma once
#include <new>
namespace legacy {
struct Code { int c; };
inline int ping() { return 1; }
struct Base { struct legacy { int unused; }; int b = 1; };
class User : public Base {
public:
  int run() {
    alignas(Code) unsigned char buf[sizeof(Code)];
    int r = 0;
    if (b) r = 2;
    if (b) ping();
    Code *p = new (buf) Code{1};
    return r + p->c;
  }
};
}
