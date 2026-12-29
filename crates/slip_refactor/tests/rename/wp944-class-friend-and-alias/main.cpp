namespace m { struct T { T(); }; typedef int A; }
namespace n {
struct T { T(int); ~T(); };
class C {
  friend T::T(int);
  friend T:: ~ T();
  friend m::T::T();
};
}
typedef n::T A;
struct D : n::T { using A::A; };
struct E : n::T { using A::T; };
void f(A *p) { p->~A(); p->~T(); }
