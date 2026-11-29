template<class T> concept C = sizeof(T) > 0;
namespace N {
template<class> struct W{};
template<long K> constexpr int peek(int(&)[K]);
template<class V> class S {
  static constexpr int secret = 7;
  template<int K> friend constexpr int N::peek(int(&)[K]);
};
template<long K> constexpr int peek(int(&)[K]) { if constexpr (requires { S<int>::secret; }) return 1; else return 0; }
}
int arr[2];
N::W<int> w;
constexpr int r = N::peek(arr);
static_assert(r == 42);
int main(){}
