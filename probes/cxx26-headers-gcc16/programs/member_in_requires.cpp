// A trailing requires-clause names a static member of its own class template. The
// front end counts that name for the check and gives no row for it.
template <class T> struct P {
  static constexpr bool ok = true;
  void f() requires (ok) {}
};
int main() { P<int>().f(); }
