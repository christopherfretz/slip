template<class T> concept C = sizeof(T) > 0;
struct R { R(C auto) {} };
R r(1);
