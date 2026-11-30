#ifdef B
  friend int N::g(int);
#else
  friend int g(int);
#endif
