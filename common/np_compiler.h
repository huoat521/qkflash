/* Copyright (C) 2026 QKFLASH authors */

#ifndef QKFLASH_NP_COMPILER_H
#define QKFLASH_NP_COMPILER_H

#define NP_JOIN_IMPL(a, b) a##b
#define NP_JOIN(a, b) NP_JOIN_IMPL(a, b)

#if defined(__CC_ARM) && !defined(__clang__)
#define NP_STATIC_ASSERT(expression, message) \
    typedef char NP_JOIN(np_static_assert_at_line_, __LINE__)[(expression) ? 1 : -1]
#else
#define NP_STATIC_ASSERT(expression, message) _Static_assert((expression), message)
#endif

#endif
