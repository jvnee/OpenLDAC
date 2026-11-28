typedef __SIZE_TYPE__ size_t;

extern void *memset(void *, int, size_t);

int main(void) {
    unsigned char bytes[514];
    void *(*volatile fill)(void *, int, size_t) = memset;
    const int values[] = {0, 0x5a, 0xff, 0x123};
    for (size_t length = 0; length <= 512; ++length) {
        for (size_t value = 0; value < sizeof(values) / sizeof(values[0]); ++value) {
            bytes[0] = 0xa5;
            bytes[length + 1] = 0x3c;
            if (fill(bytes + 1, values[value], length) != bytes + 1) return 1;
            if (bytes[0] != 0xa5 || bytes[length + 1] != 0x3c) return 2;
            for (size_t index = 1; index <= length; ++index) {
                if (bytes[index] != (unsigned char)values[value]) return 3;
            }
        }
    }
    return 0;
}
