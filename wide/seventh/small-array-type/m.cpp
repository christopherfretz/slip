// The type in the value of `names` depends on what the front end evaluated first. With the recording of odr-uses on, as in a
// judging job, it evaluates the range of the loop in the template definition too, which holds a `const char *[3]`.
#include <array>
template <class T> int first(T t) {
  int n = 0;
  for (const char *s : std::array<const char *, 3>{"a", "b", "c"}) n += s[0];
  return n + t;
}
static constexpr const char *names[] = {"x", "y", "z"}; // three: as many as above
static constexpr const char *four[] = {"x", "y", "z", "w"};
int main() { return first(names[0][0]) + four[1][0]; }
