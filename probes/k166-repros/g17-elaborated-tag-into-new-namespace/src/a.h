#pragma once
namespace legacy {
enum Flag { On = 1 };
struct S {
  enum Flag get() const { return On; }
};
}
