#pragma once
#include "smoothing.h"

#define NS_PER_MS 1000000ULL
#define LONGEST_INTERVAL_NS (100 * NS_PER_MS)
#define SHORTEST_INTERVAL_NS (NS_PER_MS / 16)

/* Every product of these, and x² + y², stays below 2^63. */
#define MOTION_LIMIT_Q16 (1LL << 31)
#define SPEED_LIMIT_Q16 (1LL << 31)
#define SENSITIVITY_LIMIT_Q16 (256LL << 16)
#define SPEED_LIMIT_SCALE_Q16 (1LL << 31)

struct axis_smoothers {
	struct smoother speed;
	struct smoother sensitivity;
	struct smoother motion;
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
	return square_root((__u64)(v.x * v.x) + (__u64)(v.y * v.y));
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

static __always_inline struct vector limit_speed(const struct params *p, struct vector motion, __u64 speed)
{
	__u64 limited = speed;

	if (limited < p->speed_min_q16)
		limited = p->speed_min_q16;
	if (limited > p->speed_max_q16)
		limited = p->speed_max_q16;
	if (limited == speed || !speed)
		return motion;
	return scale(motion, clamp((__s64)((limited << 16) / speed), 0, SPEED_LIMIT_SCALE_Q16));
}

static __always_inline __s64 axis_speed(__s64 motion, __u64 counts_to_speed_q16, __s64 weight_q16)
{
	__s64 speed = clamp((magnitude(motion) * counts_to_speed_q16) >> 16, 0, SPEED_LIMIT_Q16);

	return clamp((speed * weight_q16) >> 16, 0, SPEED_LIMIT_Q16);
}

VERIFIED_SEPARATELY __u64 combined_speed(const struct params *p __arg_nonnull, __u64 speed_x, __u64 speed_y)
{
	__u64 larger = speed_x > speed_y ? speed_x : speed_y;
	__u64 smaller = speed_x > speed_y ? speed_y : speed_x;

	if (!larger)
		return 0;
	__u32 fraction_bits = 16 - NORM_STEPS_BITS;
	__u64 ratio_q16 = (smaller << 16) / larger;
	__u64 factor_q16 = p->norm_factors_q16[NORM_STEPS];

	if (ratio_q16 < ONE_Q16) {
		__u32 step = (ratio_q16 >> fraction_bits) & (NORM_STEPS - 1);

		factor_q16 = interpolate(p->norm_factors_q16[step], p->norm_factors_q16[step + 1],
					 ratio_q16 & ((1 << fraction_bits) - 1), fraction_bits);
	}
	return (larger * factor_q16) >> 16;
}

VERIFIED_SEPARATELY __s64 look_up_sensitivity(const struct sensitivity_table *table __arg_nonnull, __u64 speed_q16)
{
	__u32 first_bit = 16 + TABLE_FIRST_OCTAVE;
	__u32 bit = highest_bit(speed_q16);

	if (bit < first_bit)
		return table->sensitivity_q16[0];
	__u32 fraction_bits = bit - TABLE_STEPS_BITS;
	__u32 step = (speed_q16 >> fraction_bits) & (TABLE_STEPS - 1);
	__u32 entry = (bit - first_bit) * TABLE_STEPS + step;

	if (entry >= TABLE_ENTRIES - 1)
		return table->sensitivity_q16[TABLE_ENTRIES - 1];
	return interpolate(table->sensitivity_q16[entry], table->sensitivity_q16[entry + 1],
			   speed_q16 & ((1ULL << fraction_bits) - 1), fraction_bits);
}

static __always_inline __s64 smoothed_sensitivity(const struct params *p, const struct sensitivity_table *table,
						  struct axis_smoothers *smoothers, __u64 speed, __s64 weight_q16,
						  __s64 time_q16)
{
	__s64 smoothed_speed = smooth(&p->speed_filter, &smoothers->speed, speed, time_q16);
	__s64 change = look_up_sensitivity(table, smoothed_speed) - ONE_Q16;
	__s64 weighted = clamp(ONE_Q16 + ((change * weight_q16) >> 16), -SENSITIVITY_LIMIT_Q16, SENSITIVITY_LIMIT_Q16);

	return smooth(&p->sensitivity_filter, &smoothers->sensitivity, weighted, time_q16);
}

static __always_inline struct vector smooth_length(const struct params *p, struct smoother *smoother,
						   struct vector motion, __s64 time_q16)
{
	if (!p->motion_filter.enabled)
		return motion;
	__s64 length = length_of(motion);

	if (!length)
		return motion;
	__s64 smoothed = smooth(&p->motion_filter, smoother, length, time_q16);

	return (struct vector){
		.x = (motion.x * ONE_Q30 / length * smoothed) >> 30,
		.y = (motion.y * ONE_Q30 / length * smoothed) >> 30,
	};
}

static __always_inline struct vector accelerate_whole(const struct params *p, struct axis_smoothers *smoothers,
						      struct vector motion, struct vector speed,
						      __s64 vertical_share, __s64 time_q16)
{
	struct vector weights = p->range_weights_q16;
	__s64 weight = weights.x + ((vertical_share * (weights.y - weights.x)) >> 16);
	__s64 sensitivity = smoothed_sensitivity(p, &p->tables[0], smoothers, combined_speed(p, speed.x, speed.y), weight,
						 time_q16);

	return smooth_length(p, &smoothers->motion, scale(motion, sensitivity), time_q16);
}

static __always_inline __s64 accelerate_axis(const struct params *p, const struct sensitivity_table *table,
					     struct axis_smoothers *smoothers, __s64 motion, __u64 speed,
					     __s64 weight_q16, __s64 time_q16)
{
	__s64 sensitivity = smoothed_sensitivity(p, table, smoothers, speed, weight_q16, time_q16);
	__s64 scaled = clamp((motion * sensitivity) >> 16, -MOTION_LIMIT_Q16, MOTION_LIMIT_Q16);

	return with_sign_of(smooth(&p->motion_filter, &smoothers->motion, magnitude(scaled), time_q16), scaled);
}

static __always_inline __s64 scale_output(__s64 motion, __s64 positive_q16, __s64 negative_q16, __s64 dpi_factor_q16)
{
	__s64 direction_q16 = motion < 0 ? negative_q16 : positive_q16;

	motion = clamp(motion, -MOTION_LIMIT_Q16, MOTION_LIMIT_Q16);
	return (motion * ((direction_q16 * dpi_factor_q16) >> 16)) >> 16;
}

static __always_inline __u64 accelerate(const struct params *p, const struct mouse *mouse,
					struct axis_smoothers smoothers[2], struct vector *motion, __u64 elapsed_ns)
{
	if (elapsed_ns < mouse->report_interval_ns)
		elapsed_ns = mouse->report_interval_ns;
	elapsed_ns = clamp(elapsed_ns, SHORTEST_INTERVAL_NS, LONGEST_INTERVAL_NS);
	__s64 time_q16 = (__s64)((elapsed_ns << 16) / NS_PER_MS);
	__u64 counts_to_speed_q16 = mouse->dpi_factor_q16 * NS_PER_MS / elapsed_ns;

	struct vector v = rotate(p, *motion);
	__u64 length = length_of(v);
	__u64 input_speed = (length * counts_to_speed_q16) >> 16;

	v = snap_to_axis(p, v, length);
	__s64 vertical_share = vertical_share_q16(v);

	v = limit_speed(p, v, input_speed);
	struct vector speed = {
		.x = axis_speed(v.x, counts_to_speed_q16, p->domain_weights_q16.x),
		.y = axis_speed(v.y, counts_to_speed_q16, p->domain_weights_q16.y),
	};

	if (p->whole) {
		v = accelerate_whole(p, &smoothers[0], v, speed, vertical_share, time_q16);
	} else {
		v.x = accelerate_axis(p, &p->tables[0], &smoothers[0], v.x, speed.x, p->range_weights_q16.x, time_q16);
		v.y = accelerate_axis(p, &p->tables[1], &smoothers[1], v.y, speed.y, p->range_weights_q16.y, time_q16);
	}

	motion->x = scale_output(v.x, p->right_q16, p->left_q16, mouse->dpi_factor_q16);
	motion->y = scale_output(v.y, p->down_q16, p->up_q16, mouse->dpi_factor_q16);
	return input_speed;
}
