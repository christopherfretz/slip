template <class T> concept Moves = requires(T &t) { iter_move(t); };
template <class T> constexpr int n = Moves<T> ? 50 : 7;
namespace lib {
struct It {};
}
namespace legacy {
struct S {};
}
int main() { return n<lib::It> - 7; }
