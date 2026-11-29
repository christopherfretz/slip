namespace n { struct x {}; }
template <class T> struct B {};
bool c = 3 < 2;
B <::n::x> y;
