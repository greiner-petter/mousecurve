// SPDX-License-Identifier: MIT OR GPL-2.0
/* Only what this program touches; libbpf matches struct_ops members and kfuncs to the running kernel's BTF by name. */
#pragma once
#include <linux/types.h>
#include <linux/bpf.h>

typedef __kernel_size_t size_t;

enum hid_report_type {
	HID_INPUT_REPORT = 0,
	HID_OUTPUT_REPORT = 1,
	HID_FEATURE_REPORT = 2,
};

struct hid_device;

struct hid_bpf_ctx {
	struct hid_device *hid;
	__u32 allocated_size;
	union {
		__s32 retval;
		__s32 size;
	};
};

struct hid_bpf_ops {
	int hid_id;
	__u32 flags;
	int (*hid_device_event)(struct hid_bpf_ctx *ctx, enum hid_report_type report_type, __u64 source);
};
