#ifdef B
template<decltype(CC+0) k> friend struct N::NM;
#else
template<decltype(CC+0) k> friend struct NM;
#endif
