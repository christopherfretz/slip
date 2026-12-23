int f(void *v) {
    if (struct Q *p = static_cast<struct Q *>(v)) return p != nullptr;
    return 0;
}
