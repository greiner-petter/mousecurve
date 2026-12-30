// SPDX-License-Identifier: MIT OR GPL-2.0
/* Mirrored by mousecurve_core::engine; engine/tests/accel checks that the sizes agree. */
#pragma once
#include <linux/types.h>

#define TABLE_STEPS_BITS 6
#define TABLE_STEPS (1 << TABLE_STEPS_BITS)
#define TABLE_OCTAVES 13
#define TABLE_ENTRIES (TABLE_OCTAVES * TABLE_STEPS + 1)
/* Q16 speeds of the table's first and last doubling: 2^-4 and 2^8 counts per ms. */
#define TABLE_FIRST_BIT 12
#define TABLE_LAST_BIT (TABLE_FIRST_BIT + TABLE_OCTAVES - 1)

/* The Lp norm as max(x, y)·f(min/max), with f(t) = (1 + t^p)^(1/p) sampled over [0, 1]. */
#define NORM_STEPS_BITS 8
#define NORM_STEPS (1 << NORM_STEPS_BITS)

#define FILTER_INPUT 0
#define FILTER_SCALE 1
#define FILTER_OUTPUT 2
#define FILTERS 3

/* A pause longer than this counts as this long. */
#define TIME_MAX_NS 100000000ULL
/* Half the interval of an 8000 Hz mouse, for mice whose polling rate is unknown. */
#define TIME_MIN_NS 62500ULL

#define MAX_MICE 256

/* -log2 of the window, cutoff, window trend and cutoff trend coefficients, in Q24. */
struct filter {
	__s64 log_q24[4];
	__u32 enabled;
	__u32 reserved;
};

/* The curve every mouse shares. All zeros is off, which is how the kernel creates it. */
struct params {
	__s64 cos_q30;
	__s64 sin_q30;
	__s64 tan_snap_q30;
	__u64 speed_min_q16;
	__u64 speed_max_q16;
	__s64 domain_x_q16;
	__s64 domain_y_q16;
	__s64 range_x_q16;
	__s64 range_y_q16;
	__s64 out_x_pos_q16;
	__s64 out_x_neg_q16;
	__s64 out_y_pos_q16;
	__s64 out_y_neg_q16;
	struct filter filters[FILTERS];
	__u32 active;
	__u32 whole;
	__u32 table[2][TABLE_ENTRIES];
	__u32 norm[NORM_STEPS + 1];
	__u32 reserved;
};

struct mouse_id {
	__u16 vendor;
	__u16 product;
};

/* What differs between mice; a mouse without an entry uses the defaults. */
struct mouse {
	__u64 dpi_q16;
	__u64 time_min_ns;
	__u32 enabled;
	__u32 reserved;
};

struct stats {
	__u64 reports;
	__u64 speed_q16;
};
