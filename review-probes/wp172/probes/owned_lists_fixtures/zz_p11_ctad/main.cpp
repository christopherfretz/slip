namespace ns {
template <class T> struct W { W(T) {} };
W w{1};
template <class T> struct Agg { T t; };
Agg ag{2};
}
