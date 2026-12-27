template <class...> using void_t = void;
#define HAS(NAME, PROPERTY) \
  template <class Tp, class = void> struct NAME { static const bool value = false; }; \
  template <class Tp> struct NAME<Tp, void_t<typename Tp::PROPERTY>> { static const bool value = true; }
HAS(has_pointer, pointer);
struct K {};
int main() { return has_pointer<K>::value; }
