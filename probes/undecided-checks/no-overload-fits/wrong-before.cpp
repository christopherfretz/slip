namespace fmt {
int to_chars(char *, char *, float);
int to_chars(char *, char *, double);
template <class T> concept Float = requires(T t, char *p) { fmt::to_chars(p, p, t); };
}
template <class T> constexpr int n = fmt::Float<T> ? 50 : 7;
struct Num {};
namespace acme { using Num = double; }
namespace legacy {
struct S { operator Num() const; };
}
int main() { return n<legacy::S>; }
