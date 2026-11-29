template<class T> concept C = sizeof(T) > 0;
namespace N {
template<class> struct W{};
template<class T> requires C<T> constexpr int peek(const T&);
template<class V> class S {
  static constexpr int secret = 7;
  template<class T> friend constexpr int N::peek(const T&) requires C<T>;
};
template<class T> requires C<T> constexpr int peek(const T&) { if constexpr (requires { S<int>::secret; }) return 1; else return 0; }
}
int arr[2];
N::W<int> w;
constexpr int r = N::peek(1);
static_assert(r == 42);
int main(){}
