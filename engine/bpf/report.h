#pragma once
#include "accel.h"

#define MAX_BYTES_PER_FIELD 3

struct field {
	__u32 bit;
	__u32 size;
	__s32 minimum;
	__s32 maximum;
};

struct layout {
	__u32 report_id;
	struct field x;
	struct field y;
};

struct mouse_state {
	struct axis_smoothers smoothers[2];
	struct smoother motion_smoother;
	struct vector leftover_q16;
	__u64 last_report_ns;
};

static __always_inline __s32 read_field(const __u8 *report, const volatile struct field *field)
{
	__u32 first_byte = field->bit / 8;
	__u32 shift = field->bit % 8;
	__u32 size = field->size;
	__u64 bytes = 0;

#pragma unroll
	for (__u32 i = 0; i < MAX_BYTES_PER_FIELD; i++)
		if (8 * i < shift + size)
			bytes |= (__u64)report[first_byte + i] << (8 * i);

	__u32 unused_bits = 64 - size;

	return (__s32)((__s64)((bytes >> shift) << unused_bits) >> unused_bits);
}

static __always_inline void write_field(__u8 *report, const volatile struct field *field, __s32 value)
{
	__u32 first_byte = field->bit / 8;
	__u32 shift = field->bit % 8;
	__u32 size = field->size;
	__u64 mask = ((1ULL << size) - 1) << shift;
	__u64 bits = ((__u64)value << shift) & mask;

#pragma unroll
	for (__u32 i = 0; i < MAX_BYTES_PER_FIELD; i++)
		if (8 * i < shift + size)
			report[first_byte + i] = (report[first_byte + i] & ~(mask >> (8 * i))) | (bits >> (8 * i));
}

static __always_inline void write_motion(__u8 *report, const volatile struct field *field, __s64 motion_q16,
					 __s64 *leftover_q16, __u64 elapsed_ns)
{
	__s64 minimum = field->minimum;
	__s64 maximum = field->maximum;
	__s64 leftover_fraction = *leftover_q16 & (ONE_Q16 - 1);
	__s64 total = motion_q16 + (elapsed_ns < LONGEST_INTERVAL_NS ? *leftover_q16 : leftover_fraction);
	__s64 counts = clamp(total >> 16, minimum, maximum);

	write_field(report, field, counts);
	*leftover_q16 = clamp(total - counts * ONE_Q16, minimum * ONE_Q16, maximum * ONE_Q16);
}

static __always_inline __u64 accelerate_report(const struct params *p, const struct mouse *mouse,
					       struct mouse_state *state, const volatile struct layout *layout,
					       __u8 *report, __u64 now_ns)
{
	struct vector motion = {
		.x = read_field(report, &layout->x) * ONE_Q16,
		.y = read_field(report, &layout->y) * ONE_Q16,
	};

	if (!motion.x && !motion.y)
		return 0;

	__u64 elapsed_ns = state->last_report_ns ? now_ns - state->last_report_ns : LONGEST_INTERVAL_NS;
	__u64 speed = accelerate(p, mouse, state->smoothers, &state->motion_smoother, &motion, elapsed_ns);

	state->last_report_ns = now_ns;
	write_motion(report, &layout->x, motion.x, &state->leftover_q16.x, elapsed_ns);
	write_motion(report, &layout->y, motion.y, &state->leftover_q16.y, elapsed_ns);
	return speed;
}
