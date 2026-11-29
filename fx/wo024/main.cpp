
namespace n { int g = 1; }
int f(int param) {
    int local_x = 10;
    extern int ext_v;
    return local_x + param + ext_v;
}
