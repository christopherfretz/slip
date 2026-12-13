#pragma once
namespace legacy {
struct Code { int c; };
struct Base { struct legacy { int unused; }; int b = 1; };
class User : public Base {
public:
  friend Code code_of(const User &u) { return Code{u.b}; }
  static int twice() { static constexpr Code K{2}; return K.c; }
};
}
