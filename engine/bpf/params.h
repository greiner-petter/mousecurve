#pragma once
#include <linux/types.h>

#define TABLE_FIRST_OCTAVE (-10)
#define TABLE_OCTAVES 25
#define TABLE_STEPS_BITS 6
#define TABLE_STEPS (1 << TABLE_STEPS_BITS)
#define TABLE_ENTRIES (TABLE_OCTAVES * TABLE_STEPS + 1)

#define MAX_MICE 256

struct vector {
	__s64 x;
	__s64 y;
};

struct average_speed {
	__s64 total_halvings_per_ms_q24;
	__s64 trend_halvings_per_ms_q24;
};

struct filter {
	struct average_speed window;
	struct average_speed cutoff;
	__u32 enabled;
	__u32 reserved;
};

struct table {
	__s32 values_q16[TABLE_ENTRIES];
};

struct params {
	__s64 rotation_cos_q30;
	__s64 rotation_sin_q30;
	__s64 snap_tan_q30;
	__u64 speed_min_q24;
	__u64 speed_max_q24;
	struct vector domain_weights_q16;
	struct vector range_weights_q16;
	__s64 right_q16;
	__s64 left_q16;
	__s64 down_q16;
	__s64 up_q16;
	struct filter speed_filter;
	struct filter sensitivity_filter;
	struct filter motion_filter;
	__u32 active;
	__u32 whole;
	struct table sensitivities[2];
	struct table norm_factors;
	__u32 reserved;
};

struct mouse_id {
	__u16 vendor;
	__u16 product;
};

struct mouse {
	__s64 dpi_factor_q24;
	__u64 report_interval_ns;
	__u32 enabled;
	__u32 reserved;
};

struct stats {
	__u64 reports;
	__u64 speed_q16;
};
