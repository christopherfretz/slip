#pragma once
namespace legacy {
struct Ref { int v; };
struct Base { int b = 0; };
struct User : Base {
  Ref get() const { return Ref{b + 1}; }
};
struct Plain {
  Ref get() const { return Ref{2}; }
};
}
