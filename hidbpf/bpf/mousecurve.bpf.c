// SPDX-License-Identifier: MIT OR GPL-2.0
#include "hid_bpf.h"
#include <bpf/bpf_helpers.h>
#include <bpf/bpf_tracing.h>

/* The kernel rounds every device's report buffer up to a multiple of 64 bytes. */
#define REPORT_BYTES 64
#define STEPS_BITS 6
#define STEPS (1 << STEPS_BITS)
#define OCTAVES 13
#define TABLE_ENTRIES (OCTAVES * STEPS + 1)
/* Q16 speeds of the table's first and last doubling: 2^-4 and 2^8 counts per ms. */
#define FIRST_BIT 12
#define LAST_BIT (FIRST_BIT + OCTAVES - 1)
#define NS_PER_MS 1000000ULL

extern __u8 *hid_bpf_get_data(struct hid_bpf_ctx *ctx, unsigned int offset, const size_t rdwr_buf_size) __ksym;

struct settings {
	__u32 report_id;
	__u32 x_bit;
	__u32 x_size;
	__u32 y_bit;
	__u32 y_size;
	__s32 minimum;
	__s32 maximum;
	__u32 y_ratio_q16;
	__u64 min_ns;
	__u64 max_ns;
};

/* Frozen at load, so the verifier treats the report layout as constants, like the fixed offsets in udev-hid-bpf's programs. */
const volatile struct settings cfg = {};
__u64 curve[TABLE_ENTRIES];

__u64 last_ns;
__s64 carry_x;
__s64 carry_y;

static __s32 get_field(__u8 *data, __u32 bit, __u32 size)
{
	__u64 raw = 0;

#pragma unroll
	for (__u32 i = 0; i < 4; i++)
		if (8 * i < bit % 8 + size)
			raw |= (__u64)data[bit / 8 + i] << (8 * i);
	raw >>= bit % 8;
	return (__s32)((__s64)(raw << (64 - size)) >> (64 - size));
}

static void set_field(__u8 *data, __u32 bit, __u32 size, __s32 value)
{
	__u64 mask = ((1ULL << size) - 1) << (bit % 8);
	__u64 bits = ((__u64)(__u32)value << (bit % 8)) & mask;

#pragma unroll
	for (__u32 i = 0; i < 4; i++)
		if (8 * i < bit % 8 + size)
			data[bit / 8 + i] = (data[bit / 8 + i] & ~(__u8)(mask >> (8 * i))) | (__u8)(bits >> (8 * i));
}

static __u32 top_bit(__u64 v)
{
	__u32 bit = 0;

	if (v >> 32) { v >>= 32; bit += 32; }
	if (v >> 16) { v >>= 16; bit += 16; }
	if (v >> 8) { v >>= 8; bit += 8; }
	if (v >> 4) { v >>= 4; bit += 4; }
	if (v >> 2) { v >>= 2; bit += 2; }
	if (v >> 1) { bit += 1; }
	return bit;
}

/*
 * Global functions are verified once, apart from their callers. Newton's method because the verifier
 * forks on every AND with a 0/-1 mask, which turned the bitwise square root into 2^32 paths.
 */
__noinline __u64 mousecurve_isqrt(__u64 n)
{
	__u64 root = 1ULL << (top_bit(n) / 2 + 1);

#pragma unroll
	for (int i = 0; i < 6; i++)
		root = (root + n / root) / 2;
	return root;
}

__noinline __u64 mousecurve_sensitivity(__u64 speed_q16)
{
	if (speed_q16 < (1ULL << FIRST_BIT))
		return curve[0];
	__u32 bit = top_bit(speed_q16);
	if (bit > LAST_BIT)
		return curve[TABLE_ENTRIES - 1];
	__u32 shift = bit - STEPS_BITS;
	__u32 index = (bit - FIRST_BIT) * STEPS + ((speed_q16 >> shift) & (STEPS - 1));
	if (index >= TABLE_ENTRIES - 1)
		return curve[TABLE_ENTRIES - 1];
	__s64 low = curve[index];
	__s64 high = curve[index + 1];
	__s64 fraction = speed_q16 & ((1ULL << shift) - 1);
	return low + (((high - low) * fraction) >> shift);
}

static __s32 scale(__s32 counts, __u64 sensitivity, __s64 *carry)
{
	__s64 total = (__s64)counts * (__s64)sensitivity + *carry;
	__s64 whole = total >> 32;

	*carry = total - (whole << 32);
	if (whole < cfg.minimum)
		return cfg.minimum;
	if (whole > cfg.maximum)
		return cfg.maximum;
	return whole;
}

SEC("struct_ops/hid_device_event")
int BPF_PROG(mousecurve_event, struct hid_bpf_ctx *hctx, enum hid_report_type type, __u64 source)
{
	__u8 *data = hid_bpf_get_data(hctx, 0, REPORT_BYTES);

	if (type != HID_INPUT_REPORT || !data)
		return 0;
	if (cfg.report_id && data[0] != cfg.report_id)
		return 0;

	__u64 now = bpf_ktime_get_ns();
	__u64 elapsed = last_ns ? now - last_ns : cfg.max_ns;
	last_ns = now;
	if (elapsed < cfg.min_ns)
		elapsed = cfg.min_ns;
	if (elapsed > cfg.max_ns)
		elapsed = cfg.max_ns;

	__s32 dx = get_field(data, cfg.x_bit, cfg.x_size);
	__s32 dy = get_field(data, cfg.y_bit, cfg.y_size);
	if (!dx && !dy)
		return 0;

	__u64 distance_q16 = mousecurve_isqrt((__u64)((__s64)dx * dx + (__s64)dy * dy) << 32);
	__u64 sens_x = mousecurve_sensitivity(distance_q16 * NS_PER_MS / elapsed);
	__u64 sens_y = (sens_x * cfg.y_ratio_q16) >> 16;

	set_field(data, cfg.x_bit, cfg.x_size, scale(dx, sens_x, &carry_x));
	set_field(data, cfg.y_bit, cfg.y_size, scale(dy, sens_y, &carry_y));
	return 0;
}

SEC(".struct_ops.link")
struct hid_bpf_ops mousecurve = {
	.hid_device_event = (void *)mousecurve_event,
};

char _license[] SEC("license") = "Dual MIT/GPL";
