template<class T> concept C = sizeof(T) > 0;
template<class T> struct G { G(T) requires C<T> {} };
G g(1);
