#define NODE_IS_BinaryOperator ~, BinaryOperator
#define NODE_IS_PointerType ~, PointerType
#define NODE_NAME_2(Ignored, Name, ...) Name
#define NODE_NAME_1(...) NODE_NAME_2(__VA_ARGS__)
#define NODE_NAME(Name) NODE_NAME_1(NODE_IS_##Name, Name, ~)
