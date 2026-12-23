template<class T> concept C = sizeof(T) > 0;
struct R { template<C T> R(T) {} };
R r(1);
