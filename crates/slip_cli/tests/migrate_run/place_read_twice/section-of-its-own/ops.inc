#ifdef GET_EVAL_PROTO
bool emitAdd(const Info &);
#endif
#ifdef GET_LINK_PROTO
bool emitAdd(const Info &);
#endif
#ifdef GET_LINK_IMPL
bool Link::emitAdd(const Info &) { return true; }
#endif
#ifdef GET_EVAL_IMPL
bool Eval::emitAdd(const Info &) { return false; }
#endif
