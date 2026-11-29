int g(int);
template <class T> concept C = requires (T t) { { t + 1 } noexcept; };
