#include "names.h"
namespace llvm { class Value; class Type; class PointerType; class BinaryOperator; }
namespace clang {
class Value { public: int v = 0; };
class Expr { public: enum K { 
#define STMT(C, P) C##Class,
#include "nodes.inc"
}; K k; };
#define STMT(C, P) class NODE_NAME(C);
#include "nodes.inc"
class BinaryOperator : public Expr { public: int f(); };
class Other : public Expr { public: int f(); };
class Type { public: enum T { 
#define TYPE(C, P) C,
#include "types.inc"
}; T t; };
#define TYPE(C, P) class NODE_NAME(C##Type);
#include "types.inc"
class PointerType : public Type { public: int g(); };
class BuiltinType : public Type { public: int g(); };
struct V {
#define STMT(C, P) int Visit##C(NODE_NAME(C) *S) { return S->f(); }
#include "nodes.inc"
#define TYPE(C, P) int Visit##C##Type(NODE_NAME(C##Type) *T) { return T->t == Type::C; }
#include "types.inc"
};
int use(V &v, BinaryOperator *b, PointerType *p, Value *x) { return v.VisitBinaryOperator(b) + v.VisitPointerType(p) + x->v; }
}
