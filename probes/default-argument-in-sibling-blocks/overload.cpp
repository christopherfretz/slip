extern "C" int printf(const char *, ...);

namespace a {
int pick(int, int b) { return b; }
int pick(long) { return 50; }

void siblings() {
  {
    int pick(int, int = 12);
    printf("%d\n", pick(0));
  }
  {
    int pick(int, int);
    int pick(long);
    printf("%d\n", pick(0));
  }
}

void nested() {
  int pick(int, int = 13);
  printf("%d\n", pick(0));
  {
    int pick(int, int);
    int pick(long);
    printf("%d\n", pick(0));
  }
}
}

int main() {
  a::siblings();
  a::nested();
}
