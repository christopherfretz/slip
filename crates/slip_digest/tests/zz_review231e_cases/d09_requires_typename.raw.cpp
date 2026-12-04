// std: c++20
#include "head.h"
template <class T, class U = void_t<typename T::X>> using AD = int;
template <class T> concept CK = requires { typename AD<T>; };
bool b = CK<n::S>;
