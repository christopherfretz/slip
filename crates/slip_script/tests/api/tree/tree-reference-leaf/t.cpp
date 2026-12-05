namespace ns {
int val = 1;
}

struct Item {
  int field;
};

int use_all(Item it) {
  Item copy = it;
  return ns::val + copy.field;
}
