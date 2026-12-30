/* Partial, because libbpf matches these to the running kernel's types by name. */
#pragma once
#include <linux/types.h>
#include <linux/bpf.h>

typedef __kernel_size_t size_t;

enum hid_report_type {
	HID_INPUT_REPORT = 0,
	HID_OUTPUT_REPORT = 1,
	HID_FEATURE_REPORT = 2,
};

/* libbpf does not match a forward declaration to the kernel's struct. */
struct hid_bpf_ctx {};

struct hid_bpf_ops {
	int hid_id;
	int (*hid_device_event)(struct hid_bpf_ctx *ctx, enum hid_report_type report_type, __u64 source);
};
