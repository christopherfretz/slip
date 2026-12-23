template<class T> concept C = sizeof(T) > 0;
template<class T> struct G { G(T); };
template<class T> requires C<T> G(T) -> G<T>;
G g(1);
