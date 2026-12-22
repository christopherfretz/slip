// §10.2, a friend declaration and an out-of-line definition: `lib` in `int
// lib::old_name` is a reference to the namespace, not to the function, and
// stays. The function's own name there is a declaration's.
namespace lib {
class box {
  friend int old_name(int);
};
int old_name(int);
}
int lib::old_name(int x) { return x; }
