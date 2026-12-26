#pragma once
#if defined(__clang__) && defined(_M_X64)
static inline unsigned __int64 _udiv128(
    unsigned __int64 high,
    unsigned __int64 low,
    unsigned __int64 divisor,
    unsigned __int64 *rem) {
    unsigned __int128 dividend = ((unsigned __int128)high << 64) | (unsigned __int128)low;
    if (rem) {
        *rem = (unsigned __int64)(dividend % divisor);
    }
    return (unsigned __int64)(dividend / divisor);
}
#endif
