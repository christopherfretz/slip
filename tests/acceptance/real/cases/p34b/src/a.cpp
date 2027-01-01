namespace legacy::proj {
struct Item { int v = 1; };
}  // namespace legacy::proj
int main()
{
    legacy::proj::Item item;
    return item.v == 1 ? 0 : 1;
}
