namespace fmt {
int to_chars(char *, char *, float);
int to_chars(char *, char *, double);
template <class T> concept Float = requires(T t, char *p) { fmt::to_chars(p, p, t); };
}
template <class T> constexpr int n = fmt::Float<T> ? 50 : 7;
namespace legacy {
struct S {};
}
int main() { return n<char *> - 7; }
