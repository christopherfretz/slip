template <class T> int f() { if constexpr (false) {
#pragma comment(lib, "m")
  } return 0; }
int x = f<int>();
