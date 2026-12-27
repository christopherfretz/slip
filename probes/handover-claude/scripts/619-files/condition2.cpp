struct P { };
template <class T> concept R = T::value || !requires { typename T::tag; };
static_assert(R<P>);
