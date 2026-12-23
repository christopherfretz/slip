template<class T> concept C = sizeof(T) > 0;
template<class T> struct G { G(T); };
G(C auto) -> G<int>;
G g(1);
