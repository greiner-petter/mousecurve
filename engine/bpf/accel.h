// SPDX-License-Identifier: MIT OR GPL-2.0
/* The curve in fixed point, shared by the BPF program and the host tests that compare it with mousecurve_core's floating-point pipeline. */
#pragma once
#include "params.h"

#ifdef __bpf__
#include <linux/bpf.h>
#include <bpf/bpf_helpers.h>

/* Global functions are verified once, apart from their callers. */
#define ACCEL_GLOBAL __noinline

struct {
	__uint(type, BPF_MAP_TYPE_ARRAY);
	__uint(max_entries, 1);
	/* By size, so libbpf-cargo skips the type: it derives Default, which large arrays lack. */
	__uint(key_size, sizeof(__u32));
	__uint(value_size, sizeof(struct params));
} params SEC(".maps");

static const struct params *accel_params(void)
{
	__u32 zero = 0;

	return bpf_map_lookup_elem(&params, &zero);
}
#else
#define ACCEL_GLOBAL static
#ifndef __always_inline
#define __always_inline inline __attribute__((always_inline))
#endif

static const struct params *accel_host_params;

static const struct params *accel_params(void)
{
	return accel_host_params;
}
#endif

#define ONE_Q16 (1LL << 16)
#define NS_PER_MS 1000000ULL
#define MAX_SCALE_Q16 (256LL << 16)
#define MAX_LIMIT_SCALE_Q16 (1LL << 31)
/* 65536 counts, beyond any 16-bit report field; keeps every product below 2^63. */
#define VECTOR_LIMIT_Q16 (1LL << 32)
#define SPEED_LIMIT_Q16 (1ULL << 31)

/* (2/π)·atan(t) for t in Q16, from atan(t) ≈ πt/4 + t(1-t)(0.2447 + 0.0663t), within 0.0015 rad on [0, 1]. */
#define ATAN_LINEAR_Q16 51472
#define ATAN_BASE_Q16 16037
#define ATAN_SLOPE_Q16 4345
#define TWO_OVER_PI_Q16 41722

static const struct params *accel_params(void);

static __always_inline __s64 accel_abs(__s64 value)
{
	return value < 0 ? -value : value;
}

static __always_inline __s64 accel_clamp(__s64 value, __s64 low, __s64 high)
{
	return value < low ? low : value > high ? high : value;
}

static __always_inline __u32 accel_top_bit(__u64 value)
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

/* Newton's method: the verifier forks on every AND with a 0/-1 mask, which made a bitwise root 2^32 paths. */
ACCEL_GLOBAL __u64 accel_isqrt(__u64 n)
{
	if (!n)
		return 0;
	__u64 root = 1ULL << (accel_top_bit(n) / 2 + 1);

#pragma unroll
	for (int i = 0; i < 6; i++)
		root = (root + n / root) / 2;
	return root;
}

ACCEL_GLOBAL __u64 accel_angle_fraction(__u64 opposite, __u64 adjacent)
{
	if (!adjacent)
		return 0;
	__s64 t = (__s64)((opposite << 16) / adjacent);
	__s64 bend = (t * (ONE_Q16 - t)) >> 16;
	__s64 atan = ((ATAN_LINEAR_Q16 * t) >> 16) + ((bend * (ATAN_BASE_Q16 + ((ATAN_SLOPE_Q16 * t) >> 16))) >> 16);

	return (__u64)((atan * TWO_OVER_PI_Q16) >> 16);
}

ACCEL_GLOBAL __s64 accel_sensitivity(__u32 curve, __u64 speed_q16)
{
	const struct params *p = accel_params();

	if (!p)
		return ONE_Q16;
	curve &= 1;
	if (speed_q16 < (1ULL << TABLE_FIRST_BIT))
		return p->table[curve][0];
	__u32 bit = accel_top_bit(speed_q16);
	if (bit > TABLE_LAST_BIT)
		return p->table[curve][TABLE_ENTRIES - 1];
	__u32 shift = bit - TABLE_STEPS_BITS;
	__u32 index = (bit - TABLE_FIRST_BIT) * TABLE_STEPS + ((speed_q16 >> shift) & (TABLE_STEPS - 1));
	if (index >= TABLE_ENTRIES - 1)
		return p->table[curve][TABLE_ENTRIES - 1];
	__s64 low = p->table[curve][index];
	__s64 high = p->table[curve][index + 1];
	__s64 fraction = (__s64)(speed_q16 & ((1ULL << shift) - 1));

	return low + (((high - low) * fraction) >> shift);
}

static __always_inline __s64 accel_weighted(__s64 sensitivity_q16, __s64 weight_q16)
{
	return accel_clamp(ONE_Q16 + (((sensitivity_q16 - ONE_Q16) * weight_q16) >> 16), -MAX_SCALE_Q16, MAX_SCALE_Q16);
}

static __always_inline __u64 accel_time(const struct params *p, __u64 elapsed_ns)
{
	if (elapsed_ns < p->time_min_ns)
		elapsed_ns = p->time_min_ns;
	if (elapsed_ns > p->time_max_ns)
		elapsed_ns = p->time_max_ns;
	return elapsed_ns ? elapsed_ns : 1;
}

/* Returns the input speed in Q16 counts per ms; the output vector is Q16 counts. */
static __always_inline __u64 accelerate(const struct params *p, __s32 dx, __s32 dy, __u64 elapsed_ns, __s64 *out_x,
					__s64 *out_y)
{
	__s64 x0 = (__s64)dx << 16;
	__s64 y0 = (__s64)dy << 16;
	__s64 x = (x0 * p->cos_q30 - y0 * p->sin_q30) >> 30;
	__s64 y = (x0 * p->sin_q30 + y0 * p->cos_q30) >> 30;
	__u64 ax = accel_abs(x);
	__u64 ay = accel_abs(y);
	__u64 length = accel_isqrt(ax * ax + ay * ay);
	__u64 fraction;

	if ((ax << 30) < ay * (__u64)p->tan_snap_q30) {
		x = 0;
		y = y < 0 ? -(__s64)length : (__s64)length;
		fraction = ONE_Q16;
	} else if ((ay << 30) < ax * (__u64)p->tan_snap_q30) {
		x = x < 0 ? -(__s64)length : (__s64)length;
		y = 0;
		fraction = 0;
	} else if (ay <= ax) {
		fraction = accel_angle_fraction(ay, ax);
	} else {
		fraction = ONE_Q16 - accel_angle_fraction(ax, ay);
	}

	__u64 rate_q16 = p->dpi_q16 * NS_PER_MS / accel_time(p, elapsed_ns);
	__u64 input_speed = (length * rate_q16) >> 16;
	__u64 limited = input_speed;

	if (limited < p->speed_min_q16)
		limited = p->speed_min_q16;
	if (limited > p->speed_max_q16)
		limited = p->speed_max_q16;
	if (limited != input_speed && input_speed) {
		__s64 scale = (__s64)((limited << 16) / input_speed);

		scale = accel_clamp(scale, 0, MAX_LIMIT_SCALE_Q16);
		x = accel_clamp((x * scale) >> 16, -VECTOR_LIMIT_Q16, VECTOR_LIMIT_Q16);
		y = accel_clamp((y * scale) >> 16, -VECTOR_LIMIT_Q16, VECTOR_LIMIT_Q16);
	}

	__u64 vx = (accel_abs(x) * rate_q16) >> 16;
	__u64 vy = (accel_abs(y) * rate_q16) >> 16;

	vx = accel_clamp((__s64)((accel_clamp(vx, 0, SPEED_LIMIT_Q16) * p->domain_x_q16) >> 16), 0, SPEED_LIMIT_Q16);
	vy = accel_clamp((__s64)((accel_clamp(vy, 0, SPEED_LIMIT_Q16) * p->domain_y_q16) >> 16), 0, SPEED_LIMIT_Q16);

	if (p->whole) {
		__u64 speed;

		if (p->norm == NORM_SUM)
			speed = vx + vy;
		else if (p->norm == NORM_MAX)
			speed = vx > vy ? vx : vy;
		else
			speed = accel_isqrt(vx * vx + vy * vy);
		__s64 weight = p->range_x_q16 + (((__s64)fraction * (p->range_y_q16 - p->range_x_q16)) >> 16);
		__s64 scale = accel_weighted(accel_sensitivity(0, speed), weight);

		x = (x * scale) >> 16;
		y = (y * scale) >> 16;
	} else {
		x = (x * accel_weighted(accel_sensitivity(0, vx), p->range_x_q16)) >> 16;
		y = (y * accel_weighted(accel_sensitivity(1, vy), p->range_y_q16)) >> 16;
	}

	x = accel_clamp(x, -VECTOR_LIMIT_Q16, VECTOR_LIMIT_Q16);
	y = accel_clamp(y, -VECTOR_LIMIT_Q16, VECTOR_LIMIT_Q16);
	*out_x = (x * (x < 0 ? p->out_x_neg_q16 : p->out_x_pos_q16)) >> 16;
	*out_y = (y * (y < 0 ? p->out_y_neg_q16 : p->out_y_pos_q16)) >> 16;
	return input_speed;
}

/* Whole counts out, the remainder carried into the next report. */
static __always_inline __s32 accel_take(__s64 value_q16, __s64 *carry_q16, __s32 minimum, __s32 maximum)
{
	__s64 total = value_q16 + *carry_q16;
	__s64 whole = total >> 16;

	*carry_q16 = total - (whole << 16);
	return (__s32)accel_clamp(whole, minimum, maximum);
}
