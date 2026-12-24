template <class T> concept Moves = requires(T &t) { iter_move(t); };
template <class T> constexpr int n = Moves<T> ? 50 : 7;
namespace acme { template <class T> int iter_move(T &); }
namespace legacy {
struct S {};
}
int main() { return n<legacy::S>; }
