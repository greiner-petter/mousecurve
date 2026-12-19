// SPDX-License-Identifier: MIT OR GPL-2.0
/* Mirrored by mousecurve_core::engine::Params and Stats; keep both in step. */
#pragma once
#include <linux/types.h>

#define TABLE_STEPS_BITS 6
#define TABLE_STEPS (1 << TABLE_STEPS_BITS)
#define TABLE_OCTAVES 13
#define TABLE_ENTRIES (TABLE_OCTAVES * TABLE_STEPS + 1)
/* Q16 speeds of the table's first and last doubling: 2^-4 and 2^8 counts per ms. */
#define TABLE_FIRST_BIT 12
#define TABLE_LAST_BIT (TABLE_FIRST_BIT + TABLE_OCTAVES - 1)

#define NORM_EUCLIDEAN 0
#define NORM_SUM 1
#define NORM_MAX 2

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
	__u64 dpi_q16;
	__u64 time_min_ns;
	__u64 time_max_ns;
	__s64 out_x_pos_q16;
	__s64 out_x_neg_q16;
	__s64 out_y_pos_q16;
	__s64 out_y_neg_q16;
	__u32 active;
	__u32 whole;
	__u32 norm;
	__u32 reserved;
	__u32 table[2][TABLE_ENTRIES];
};

struct stats {
	__u64 reports;
	__u64 speed_q16;
};
