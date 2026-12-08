template <class T> struct CD { void (*(*cb)(int (*q[sizeof(typename T::X)])(int)))(typename T::X);
#ifdef PROOF
  static_assert(!__is_same(typename T::X, Base::X), "binds Base::X");
#endif
};
