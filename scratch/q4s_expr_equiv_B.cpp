template<class T> concept C = sizeof(T) > 0;
namespace N {
template<class> struct W{};
template<int K> constexpr int peek(int(&)[K+1]);
template<class V> class S {
  static constexpr int secret = 7;
  template<int K> friend constexpr int N::peek(int(&)[1+K]);
};
template<int K> constexpr int peek(int(&)[K+1]) { if constexpr (requires { S<int>::secret; }) return 1; else return 0; }
}
int arr[2];
N::W<int> w;
constexpr int r = N::peek<1>(arr);
static_assert(r == 42);
int main(){}
