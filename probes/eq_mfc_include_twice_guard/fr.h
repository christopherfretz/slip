#pragma once
#ifdef B
template<decltype(K+0) k> friend struct N::X;
#else
template<decltype(K+0) k> friend struct X;
#endif
