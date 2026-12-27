template <class...> using void_t = void;

  template <class Tp, class = void> struct has_pointer { static const bool value = false; };
  template <class Tp> struct has_pointer<Tp, void_t<typename Tp::pointer>> { static const bool value = true; }
;
struct K {};
int main() { return has_pointer<K>::value; }
