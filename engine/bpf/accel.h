// SPDX-License-Identifier: MIT OR GPL-2.0
/* The curve in fixed point, shared by the BPF program and the host tests that compare it with mousecurve_core's floating-point pipeline. */
#pragma once
#include "params.h"

struct accel_average {
	__s64 total_q16;
	__s64 trend_q16;
};

/* A window and a cutoff average for each filter, of each axis. */
#define AVERAGES (2 * FILTERS * 2)

struct accel_state {
	struct accel_average averages[AVERAGES];
};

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

struct accel_state smoothing;

static struct accel_state *accel_state(void)
{
	return &smoothing;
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

static struct accel_state *accel_host_state;

static struct accel_state *accel_state(void)
{
	return accel_host_state;
}
#endif

#define ONE_Q16 (1LL << 16)
#define ONE_Q24 (1LL << 24)
#define ONE_Q30 (1LL << 30)
#define NS_PER_MS 1000000ULL
#define MAX_SCALE_Q16 (256LL << 16)
#define MAX_LIMIT_SCALE_Q16 (1LL << 31)
/* 32768 counts, the reach of a 16-bit report field; keeps every product, and x² + y², below 2^63. */
#define VECTOR_LIMIT_Q16 (1LL << 31)
#define SPEED_LIMIT_Q16 (1ULL << 31)
#define AVERAGE_LIMIT_Q16 (1LL << 32)
#define TREND_LIMIT_Q16 (1LL << 32)
#define LN2_Q30 744261118LL
/* Smoothing's step 1 - c^time is 1 beyond this many halvings. */
#define MAX_HALVINGS 24

/* (2/π)·atan(t) for t in Q16, from atan(t) ≈ πt/4 + t(1-t)(0.2447 + 0.0663t), within 0.0015 rad on [0, 1]. */
#define ATAN_LINEAR_Q16 51472
#define ATAN_BASE_Q16 16037
#define ATAN_SLOPE_Q16 4345
#define TWO_OVER_PI_Q16 41722

/* Keeps clang from folding away a bounds check that the verifier needs to see. */
#define accel_bounded(value) asm volatile("" : "+r"(value))

static __always_inline __s64 accel_abs(__s64 value)
{
	return value < 0 ? -value : value;
}

static __always_inline __s64 accel_clamp(__s64 value, __s64 low, __s64 high)
{
	return value < low ? low : value > high ? high : value;
}

/* Signed division by a positive number, which BPF before cpu v4 lacks. */
static __always_inline __s64 accel_divide(__s64 numerator, __u64 denominator)
{
	if (!denominator)
		return 0;
	__s64 quotient = (__s64)((__u64)accel_abs(numerator) / denominator);

	return numerator < 0 ? -quotient : quotient;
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

ACCEL_GLOBAL __u64 accel_norm(__u64 vx_q16, __u64 vy_q16)
{
	const struct params *p = accel_params();
	__u64 larger = vx_q16 > vy_q16 ? vx_q16 : vy_q16;
	__u64 smaller = vx_q16 > vy_q16 ? vy_q16 : vx_q16;

	if (!p || !larger)
		return larger;
	__u64 t = (smaller << 16) / larger;
	__s64 factor = p->norm[NORM_STEPS];

	if (t < ONE_Q16) {
		__u32 index = (t >> (16 - NORM_STEPS_BITS)) & (NORM_STEPS - 1);
		__s64 fraction = (__s64)(t & ((1 << (16 - NORM_STEPS_BITS)) - 1));
		__s64 low = p->norm[index];
		__s64 high = p->norm[index + 1];

		factor = low + (((high - low) * fraction) >> (16 - NORM_STEPS_BITS));
	}
	return (larger * (__u64)factor) >> 16;
}

/* 1 - 2^(-log·time) in Q24, how far an average moves towards a new value; 2^-f from the series of e^-(f·ln 2). */
ACCEL_GLOBAL __s64 accel_step(__s64 log_q24, __s64 time_q16)
{
	__u64 halvings = ((__u64)log_q24 * (__u64)time_q16) >> 24;

	if (halvings >= ((__u64)MAX_HALVINGS << 16))
		return ONE_Q24;
	__u64 y = ((halvings & 0xffff) * LN2_Q30) >> 16;
	__u64 power = ONE_Q30;

#pragma unroll
	for (__u64 k = 7; k >= 1; k--)
		power = ONE_Q30 - ((y * power) >> 30) / k;
	return ONE_Q24 - (__s64)((power >> (halvings >> 16)) >> 6);
}

/* Average number index is 2·(3·axis + filter) for the window, plus 1 for the cutoff. */
ACCEL_GLOBAL __s64 accel_average(__u32 index, __s64 value_q16, __s64 time_q16)
{
	const struct params *p = accel_params();
	struct accel_state *state = accel_state();

	__u32 kind = (index / 2) % FILTERS;

	accel_bounded(kind);
	if (!p || !state || index >= AVERAGES || kind >= FILTERS)
		return value_q16;
	const struct filter *f = &p->filters[kind];
	struct accel_average *a = &state->averages[index];
	__s64 step_q24 = accel_step(f->log_q24[index % 2], time_q16);
	__s64 trend_step_q24 = accel_step(f->log_q24[2 + index % 2], time_q16);
	__s64 previous = a->total_q16;
	/* Raw Accel damps the trend by 0.75 on every report. */
	__s64 trend = a->trend_q16 - (a->trend_q16 >> 2);
	__s64 total = accel_clamp(previous + ((trend * time_q16) >> 16), -AVERAGE_LIMIT_Q16, AVERAGE_LIMIT_Q16);

	total = accel_clamp(total + ((step_q24 * (value_q16 - total)) >> 24), 0, AVERAGE_LIMIT_Q16);
	__s64 rising = accel_clamp(accel_divide((total - previous) << 16, time_q16), -TREND_LIMIT_Q16, TREND_LIMIT_Q16);

	a->total_q16 = total;
	a->trend_q16 = accel_clamp(trend + ((trend_step_q24 * (rising - trend)) >> 24), -TREND_LIMIT_Q16, TREND_LIMIT_Q16);
	return total;
}

/* Slot is 3·axis + filter. */
ACCEL_GLOBAL __s64 accel_filter(__u32 slot, __s64 value_q16, __s64 time_q16)
{
	const struct params *p = accel_params();

	if (!p || slot >= 2 * FILTERS || !p->filters[slot % FILTERS].enabled)
		return value_q16;
	value_q16 = accel_clamp(value_q16, -AVERAGE_LIMIT_Q16, AVERAGE_LIMIT_Q16);
	__s64 window = accel_average(2 * slot, value_q16, time_q16);
	__s64 cutoff = accel_average(2 * slot + 1, value_q16, time_q16);

	return window < cutoff ? window : cutoff;
}

static __always_inline __s64 accel_weighted(__s64 sensitivity_q16, __s64 weight_q16)
{
	return accel_clamp(ONE_Q16 + (((sensitivity_q16 - ONE_Q16) * weight_q16) >> 16), -MAX_SCALE_Q16, MAX_SCALE_Q16);
}

static __always_inline __u64 accel_time(const struct mouse *m, __u64 elapsed_ns)
{
	if (elapsed_ns < m->time_min_ns)
		elapsed_ns = m->time_min_ns;
	if (elapsed_ns > TIME_MAX_NS)
		elapsed_ns = TIME_MAX_NS;
	return elapsed_ns ? elapsed_ns : 1;
}

static __always_inline __s64 accel_axis(__u32 axis, __s64 value, __u64 speed, __s64 range_q16, __s64 time_q16)
{
	speed = accel_filter(FILTERS * axis + FILTER_INPUT, speed, time_q16);
	__s64 scale = accel_filter(FILTERS * axis + FILTER_SCALE, accel_weighted(accel_sensitivity(axis, speed), range_q16),
				   time_q16);

	value = accel_clamp((value * scale) >> 16, -VECTOR_LIMIT_Q16, VECTOR_LIMIT_Q16);
	__s64 smoothed = accel_filter(FILTERS * axis + FILTER_OUTPUT, accel_abs(value), time_q16);

	return value < 0 ? -smoothed : smoothed;
}

/* Returns the input speed in Q16 counts per ms; the output vector is Q16 counts. */
static __always_inline __u64 accelerate(const struct params *p, const struct mouse *m, __s32 dx, __s32 dy,
					__u64 elapsed_ns, __s64 *out_x, __s64 *out_y)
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

	__u64 elapsed = accel_time(m, elapsed_ns);
	__s64 time_q16 = (__s64)((elapsed << 16) / NS_PER_MS);
	__u64 rate_q16 = m->dpi_q16 * NS_PER_MS / elapsed;
	__u64 input_speed = (length * rate_q16) >> 16;
	__u64 limited = input_speed;

	if (limited < p->speed_min_q16)
		limited = p->speed_min_q16;
	if (limited > p->speed_max_q16)
		limited = p->speed_max_q16;
	if (limited != input_speed && input_speed) {
		__s64 scale = accel_clamp((__s64)((limited << 16) / input_speed), 0, MAX_LIMIT_SCALE_Q16);

		x = accel_clamp((x * scale) >> 16, -VECTOR_LIMIT_Q16, VECTOR_LIMIT_Q16);
		y = accel_clamp((y * scale) >> 16, -VECTOR_LIMIT_Q16, VECTOR_LIMIT_Q16);
	}

	__u64 vx = (accel_abs(x) * rate_q16) >> 16;
	__u64 vy = (accel_abs(y) * rate_q16) >> 16;

	vx = accel_clamp((__s64)((accel_clamp(vx, 0, SPEED_LIMIT_Q16) * p->domain_x_q16) >> 16), 0, SPEED_LIMIT_Q16);
	vy = accel_clamp((__s64)((accel_clamp(vy, 0, SPEED_LIMIT_Q16) * p->domain_y_q16) >> 16), 0, SPEED_LIMIT_Q16);

	if (p->whole) {
		__u64 speed = accel_filter(FILTER_INPUT, accel_norm(vx, vy), time_q16);
		__s64 weight = p->range_x_q16 + (((__s64)fraction * (p->range_y_q16 - p->range_x_q16)) >> 16);
		__s64 scale = accel_filter(FILTER_SCALE, accel_weighted(accel_sensitivity(0, speed), weight), time_q16);

		x = accel_clamp((x * scale) >> 16, -VECTOR_LIMIT_Q16, VECTOR_LIMIT_Q16);
		y = accel_clamp((y * scale) >> 16, -VECTOR_LIMIT_Q16, VECTOR_LIMIT_Q16);
		__u64 size = p->filters[FILTER_OUTPUT].enabled ? accel_isqrt((__u64)(x * x) + (__u64)(y * y)) : 0;

		if (size) {
			__s64 smoothed = accel_filter(FILTER_OUTPUT, size, time_q16);

			x = (accel_divide(x * ONE_Q30, size) * smoothed) >> 30;
			y = (accel_divide(y * ONE_Q30, size) * smoothed) >> 30;
		}
	} else {
		x = accel_axis(0, x, vx, p->range_x_q16, time_q16);
		y = accel_axis(1, y, vy, p->range_y_q16, time_q16);
	}

	x = accel_clamp(x, -VECTOR_LIMIT_Q16, VECTOR_LIMIT_Q16);
	y = accel_clamp(y, -VECTOR_LIMIT_Q16, VECTOR_LIMIT_Q16);
	__s64 scale_x = ((x < 0 ? p->out_x_neg_q16 : p->out_x_pos_q16) * (__s64)m->dpi_q16) >> 16;
	__s64 scale_y = ((y < 0 ? p->out_y_neg_q16 : p->out_y_pos_q16) * (__s64)m->dpi_q16) >> 16;

	*out_x = (x * scale_x) >> 16;
	*out_y = (y * scale_y) >> 16;
	return input_speed;
}

/* Whole counts out. The next report gets the remainder, and up to one full report of what the field could not hold. */
static __always_inline __s32 accel_take(__s64 value_q16, __s64 *carry_q16, __s32 minimum, __s32 maximum)
{
	__s64 total = value_q16 + *carry_q16;
	__s64 whole = accel_clamp(total >> 16, minimum, maximum);

	*carry_q16 = accel_clamp(total - whole * ONE_Q16, minimum * ONE_Q16, maximum * ONE_Q16);
	return (__s32)whole;
}

/* After a pause only the fraction still counts; older motion would show up as a jump. */
static __always_inline __s64 accel_rested(__s64 carry_q16, __u64 elapsed_ns)
{
	return elapsed_ns >= TIME_MAX_NS ? carry_q16 & (ONE_Q16 - 1) : carry_q16;
}
