#include <type_traits>
namespace legacy {
template <class T> requires (std::is_integral_v<T>) struct G { int m(); };
template <class T> requires (std::is_integral_v<T>) int G<T>::m() { return 7; }
int g() { return G<int>().m(); }
}
int main() { return legacy::g(); }
