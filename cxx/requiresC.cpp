template <class T> concept f = requires { requires requires { requires requires { requires true; }; }; };
