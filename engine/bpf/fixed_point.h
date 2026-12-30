#pragma once
#include "params.h"

#ifdef __bpf__
#include <linux/bpf.h>
#include <bpf/bpf_helpers.h>
#define VERIFIED_SEPARATELY __noinline
#else
#define VERIFIED_SEPARATELY static
#define __arg_nonnull
#ifndef __always_inline
#define __always_inline inline __attribute__((always_inline))
#endif
#endif

#define ONE_Q16 (1LL << 16)
#define ONE_Q24 (1LL << 24)
#define ONE_Q30 (1LL << 30)

#define SQUARE_ROOT_ROUNDS 6
#define LN2_Q30 744261118LL
#define EXPONENTIAL_TERMS 7

/* atan(t) ≈ πt/4 + t(1-t)(0.2447 + 0.0663t), within 0.0015 rad on [0, 1]. */
#define ATAN_LINEAR_Q16 51472
#define ATAN_BASE_Q16 16037
#define ATAN_SLOPE_Q16 4345
#define TWO_OVER_PI_Q16 41722

static __always_inline __s64 magnitude(__s64 value)
{
	return value < 0 ? -value : value;
}

static __always_inline __s64 with_sign_of(__s64 size, __s64 signed_value)
{
	return signed_value < 0 ? -size : size;
}

static __always_inline __s64 clamp(__s64 value, __s64 low, __s64 high)
{
	return value < low ? low : value > high ? high : value;
}

static __always_inline __s64 interpolate(__s64 low, __s64 high, __u64 fraction, __u32 fraction_bits)
{
	return low + (((high - low) * (__s64)fraction) >> fraction_bits);
}

static __always_inline __u32 highest_bit(__u64 value)
{
	__u32 bit = 0;

	if (value >> 32) { value >>= 32; bit += 32; }
	if (value >> 16) { value >>= 16; bit += 16; }
	if (value >> 8) { value >>= 8; bit += 8; }
	if (value >> 4) { value >>= 4; bit += 4; }
	if (value >> 2) { value >>= 2; bit += 2; }
	if (value >> 1) { bit += 1; }
	return bit;
}

/* Newton's method, because the verifier forks on every bit of a bitwise root, which made 2^32 paths. */
VERIFIED_SEPARATELY __u64 square_root(__u64 value)
{
	if (!value)
		return 0;
	__u64 root = 1ULL << (highest_bit(value) / 2 + 1);

#pragma unroll
	for (int round = 0; round < SQUARE_ROOT_ROUNDS; round++)
		root = (root + value / root) / 2;
	return root;
}

VERIFIED_SEPARATELY __u64 share_of_right_angle_q16(__u64 opposite, __u64 adjacent)
{
	if (!adjacent)
		return 0;
	__s64 t = (__s64)((opposite << 16) / adjacent);
	__s64 bend = (t * (ONE_Q16 - t)) >> 16;
	__s64 atan = ((ATAN_LINEAR_Q16 * t) >> 16) + ((bend * (ATAN_BASE_Q16 + ((ATAN_SLOPE_Q16 * t) >> 16))) >> 16);

	return (__u64)((atan * TWO_OVER_PI_Q16) >> 16);
}

static __always_inline __s64 half_to_the_power_of_q24(__u64 halvings_q16)
{
	__u64 whole_halvings = halvings_q16 >> 16;
	__u64 exponent_q30 = ((halvings_q16 & (ONE_Q16 - 1)) * LN2_Q30) >> 16;
	__u64 exponential_q30 = ONE_Q30;

	if (whole_halvings >= 24)
		return 0;
#pragma unroll
	for (__u64 term = EXPONENTIAL_TERMS; term >= 1; term--)
		exponential_q30 = ONE_Q30 - ((exponent_q30 * exponential_q30) >> 30) / term;
	return (__s64)((exponential_q30 >> whole_halvings) >> 6);
}
