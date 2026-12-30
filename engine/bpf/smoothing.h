#pragma once
#include "fixed_point.h"

#define AVERAGE_LIMIT_Q16 (1LL << 32)
#define TREND_LIMIT_Q16 (1LL << 32)

struct average {
	__s64 total_q16;
	__s64 trend_q16;
};

struct smoother {
	struct average window;
	struct average cutoff;
};

VERIFIED_SEPARATELY __s64 move_towards(__s64 from_q16, __s64 to_q16, __s64 halvings_per_ms_q24, __s64 time_q16)
{
	__u64 halvings_q16 = ((__u64)halvings_per_ms_q24 * (__u64)time_q16) >> 24;
	__s64 step_q24 = ONE_Q24 - half_to_the_power_of_q24(halvings_q16);

	return from_q16 + ((step_q24 * (to_q16 - from_q16)) >> 24);
}

VERIFIED_SEPARATELY __s64 update_average(struct average *average __arg_nonnull,
					 const struct average_speed *speed __arg_nonnull, __s64 value_q16, __s64 time_q16)
{
	__s64 previous = average->total_q16;
	/* Raw Accel multiplies the trend by 0.75 on every report. */
	__s64 trend = average->trend_q16 - (average->trend_q16 >> 2);
	__s64 expected = clamp(previous + ((trend * time_q16) >> 16), -AVERAGE_LIMIT_Q16, AVERAGE_LIMIT_Q16);
	/* The trend must not carry the average past zero. */
	__s64 lowest = previous < 0 || value_q16 < 0 ? -AVERAGE_LIMIT_Q16 : 0;
	__s64 highest = previous > 0 || value_q16 > 0 ? AVERAGE_LIMIT_Q16 : 0;
	__s64 total = clamp(move_towards(expected, value_q16, speed->total_halvings_per_ms_q24, time_q16), lowest,
			    highest);
	__s64 new_trend = clamp((total - previous) * ONE_Q16 / time_q16, -TREND_LIMIT_Q16, TREND_LIMIT_Q16);

	average->total_q16 = total;
	average->trend_q16 = clamp(move_towards(trend, new_trend, speed->trend_halvings_per_ms_q24, time_q16),
				   -TREND_LIMIT_Q16, TREND_LIMIT_Q16);
	return total;
}

VERIFIED_SEPARATELY __s64 smooth(const struct filter *filter __arg_nonnull, struct smoother *smoother __arg_nonnull,
				 __s64 value_q16, __s64 time_q16)
{
	if (!filter->enabled)
		return value_q16;
	value_q16 = clamp(value_q16, -AVERAGE_LIMIT_Q16, AVERAGE_LIMIT_Q16);
	__s64 window = update_average(&smoother->window, &filter->window, value_q16, time_q16);
	__s64 cutoff = update_average(&smoother->cutoff, &filter->cutoff, value_q16, time_q16);

	return clamp(window, cutoff < 0 ? cutoff : 0, cutoff > 0 ? cutoff : 0);
}
