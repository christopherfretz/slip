extern "C" {
namespace ns {
void c1();
extern "C++" void cxx1();
extern "C++" {
void cxx2();
int cxxv;
}
struct S {};
int cv;
}
}
namespace ns2 {
extern "C" int cv2;
extern "C++" void plain2();
}
