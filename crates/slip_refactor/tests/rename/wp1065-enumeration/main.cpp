namespace n {
enum class T : int;
enum class T : int { A, B };
enum T later(enum T x);
struct S { T held; };
}
namespace m { enum E { T }; }
n::T f(n::S s) {
  using enum n::T;
  using n::T;
  return s.held == B ? T::A : (n::T)m::T;
}
