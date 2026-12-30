#pragma once
#include "smoothing.h"

#define NS_PER_MS 1000000ULL
#define LONGEST_INTERVAL_NS (100 * NS_PER_MS)
#define SHORTEST_INTERVAL_NS (NS_PER_MS / 16)

/* Every product of these stays below 2^63, and x² + y² below 2^64. */
#define MOTION_LIMIT_Q16 (1LL << 31)
#define SPEED_LIMIT_Q16 (1LL << 31)
#define SENSITIVITY_LIMIT_Q16 (256LL << 16)

struct axis_smoothers {
	struct smoother speed;
	struct smoother sensitivity;
};

static __always_inline struct vector rotate(const struct params *p, struct vector v)
{
	return (struct vector){
		.x = (v.x * p->rotation_cos_q30 - v.y * p->rotation_sin_q30) >> 30,
		.y = (v.x * p->rotation_sin_q30 + v.y * p->rotation_cos_q30) >> 30,
	};
}

static __always_inline __u64 length_of(struct vector v)
{
	return square_root(magnitude(v.x) * (__u64)magnitude(v.x) + magnitude(v.y) * (__u64)magnitude(v.y));
}

static __always_inline struct vector scale(struct vector v, __s64 scale_q16)
{
	return (struct vector){
		.x = clamp((v.x * scale_q16) >> 16, -MOTION_LIMIT_Q16, MOTION_LIMIT_Q16),
		.y = clamp((v.y * scale_q16) >> 16, -MOTION_LIMIT_Q16, MOTION_LIMIT_Q16),
	};
}

static __always_inline struct vector snap_to_axis(const struct params *p, struct vector v, __s64 length)
{
	__u64 horizontal = magnitude(v.x);
	__u64 vertical = magnitude(v.y);

	if ((horizontal << 30) < vertical * (__u64)p->snap_tan_q30)
		return (struct vector){ .x = 0, .y = with_sign_of(length, v.y) };
	if ((vertical << 30) < horizontal * (__u64)p->snap_tan_q30)
		return (struct vector){ .x = with_sign_of(length, v.x), .y = 0 };
	return v;
}

static __always_inline __s64 vertical_share_q16(struct vector v)
{
	__u64 horizontal = magnitude(v.x);
	__u64 vertical = magnitude(v.y);

	return vertical <= horizontal ? share_of_right_angle_q16(vertical, horizontal)
			       : ONE_Q16 - share_of_right_angle_q16(horizontal, vertical);
}

static __always_inline struct vector limit_speed(const struct params *p, struct vector motion, __u64 speed_q24)
{
	__u64 limited_q24 = speed_q24;

	if (limited_q24 < p->speed_min_q24)
		limited_q24 = p->speed_min_q24;
	if (limited_q24 > p->speed_max_q24)
		limited_q24 = p->speed_max_q24;
	if (limited_q24 == speed_q24 || !speed_q24)
		return motion;
	return scale(motion, (limited_q24 << 16) / speed_q24);
}

static __always_inline __s64 axis_speed(__s64 motion, __s64 per_ms_q24, __s64 weight_q16)
{
	__s64 speed = clamp((magnitude(motion) * per_ms_q24) >> 24, 0, SPEED_LIMIT_Q16);

	return clamp((speed * weight_q16) >> 16, 0, SPEED_LIMIT_Q16);
}

VERIFIED_SEPARATELY __s64 look_up(const struct table *table __arg_nonnull, __u64 position_q16)
{
	__u32 first_bit = 16 + TABLE_FIRST_OCTAVE;
	__u32 bit = highest_bit(position_q16);

	if (bit < first_bit)
		return table->values_q16[0];
	__u32 fraction_bits = bit - TABLE_STEPS_BITS;
	__u32 step = (position_q16 >> fraction_bits) & (TABLE_STEPS - 1);
	__u32 entry = (bit - first_bit) * TABLE_STEPS + step;

	if (entry >= TABLE_ENTRIES - 1)
		return table->values_q16[TABLE_ENTRIES - 1];
	return interpolate(table->values_q16[entry], table->values_q16[entry + 1],
			   position_q16 & ((1ULL << fraction_bits) - 1), fraction_bits);
}

static __always_inline __u64 combined_speed(const struct params *p, __u64 speed_x, __u64 speed_y)
{
	__u64 larger = speed_x > speed_y ? speed_x : speed_y;
	__u64 smaller = speed_x > speed_y ? speed_y : speed_x;

	if (!smaller)
		return larger;
	return (larger * (__u64)look_up(&p->norm_factors, (larger << 16) / smaller)) >> 16;
}

static __always_inline __s64 smoothed_sensitivity(const struct params *p, const struct table *table,
						  struct axis_smoothers *smoothers, __u64 speed, __s64 weight_q16,
						  __s64 time_q16)
{
	__s64 smoothed_speed = smooth(&p->speed_filter, &smoothers->speed, speed, time_q16);
	__s64 change = look_up(table, smoothed_speed) - ONE_Q16;
	__s64 weighted = clamp(ONE_Q16 + ((change * weight_q16) >> 16), -SENSITIVITY_LIMIT_Q16, SENSITIVITY_LIMIT_Q16);

	return smooth(&p->sensitivity_filter, &smoothers->sensitivity, weighted, time_q16);
}

static __always_inline struct vector scale_smoothly(const struct params *p, struct smoother *smoother,
						    struct vector motion, __s64 sensitivity_q16, __s64 time_q16)
{
	if (!p->motion_filter.enabled)
		return scale(motion, sensitivity_q16);
	__s64 length = length_of(motion);
	__s64 scaled = clamp((length * sensitivity_q16) >> 16, -MOTION_LIMIT_Q16, MOTION_LIMIT_Q16);
	__s64 smoothed = smooth(&p->motion_filter, smoother, scaled, time_q16);

	if (!length)
		return motion;
	return (struct vector){
		.x = (motion.x * ONE_Q30 / length * smoothed) >> 30,
		.y = (motion.y * ONE_Q30 / length * smoothed) >> 30,
	};
}

static __always_inline __s64 combined_sensitivity(const struct params *p, struct axis_smoothers *smoothers,
						  struct vector speed, __s64 vertical_share, __s64 time_q16)
{
	struct vector weights = p->range_weights_q16;
	__s64 weight = weights.x + ((vertical_share * (weights.y - weights.x)) >> 16);
	__u64 combined = combined_speed(p, speed.x, speed.y);

	return smoothed_sensitivity(p, &p->sensitivities[0], smoothers, combined, weight, time_q16);
}

static __always_inline __s64 accelerate_axis(const struct params *p, const struct table *table,
					     struct axis_smoothers *smoothers, __s64 motion, __u64 speed,
					     __s64 weight_q16, __s64 time_q16)
{
	__s64 sensitivity = smoothed_sensitivity(p, table, smoothers, speed, weight_q16, time_q16);

	return clamp((motion * sensitivity) >> 16, -MOTION_LIMIT_Q16, MOTION_LIMIT_Q16);
}

static __always_inline __s64 to_normalized_dpi(__s64 motion, __s64 dpi_factor_q24)
{
	return clamp((motion * dpi_factor_q24) >> 24, -MOTION_LIMIT_Q16, MOTION_LIMIT_Q16);
}

static __always_inline __s64 scale_output(__s64 motion, __s64 positive_q16, __s64 negative_q16)
{
	return (motion * (motion < 0 ? negative_q16 : positive_q16)) >> 16;
}

static __always_inline __u64 accelerate(const struct params *p, const struct mouse *mouse,
					struct axis_smoothers smoothers[2], struct smoother *motion_smoother,
					struct vector *motion, __u64 elapsed_ns)
{
	if (elapsed_ns < mouse->report_interval_ns)
		elapsed_ns = mouse->report_interval_ns;
	elapsed_ns = clamp(elapsed_ns, SHORTEST_INTERVAL_NS, LONGEST_INTERVAL_NS);
	__s64 time_q16 = (__s64)((elapsed_ns << 16) / NS_PER_MS);
	__s64 per_ms_q24 = (__s64)((NS_PER_MS << 24) / elapsed_ns);

	struct vector v = rotate(p, (struct vector){
		.x = to_normalized_dpi(motion->x, mouse->dpi_factor_q24),
		.y = to_normalized_dpi(motion->y, mouse->dpi_factor_q24),
	});
	__u64 length = length_of(v);
	__u64 input_speed_q24 = (length * per_ms_q24) >> 16;

	v = snap_to_axis(p, v, length);
	__s64 vertical_share = vertical_share_q16(v);

	v = limit_speed(p, v, input_speed_q24);
	struct vector speed = {
		.x = axis_speed(v.x, per_ms_q24, p->domain_weights_q16.x),
		.y = axis_speed(v.y, per_ms_q24, p->domain_weights_q16.y),
	};

	__s64 sensitivity_q16 = ONE_Q16;

	if (p->whole) {
		sensitivity_q16 = combined_sensitivity(p, &smoothers[0], speed, vertical_share, time_q16);
	} else {
		struct vector weights = p->range_weights_q16;

		v.x = accelerate_axis(p, &p->sensitivities[0], &smoothers[0], v.x, speed.x, weights.x, time_q16);
		v.y = accelerate_axis(p, &p->sensitivities[1], &smoothers[1], v.y, speed.y, weights.y, time_q16);
	}
	v = scale_smoothly(p, motion_smoother, v, sensitivity_q16, time_q16);

	motion->x = scale_output(v.x, p->right_q16, p->left_q16);
	motion->y = scale_output(v.y, p->down_q16, p->up_q16);
	return input_speed_q24 >> 8;
}
