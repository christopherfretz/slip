#ifdef B
template<int v> requires (v > alignof(V)) friend struct N::Y;
#else
template<int v> requires (v > sizeof(V)) friend struct N::Y;
#endif
