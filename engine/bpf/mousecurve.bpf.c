// SPDX-License-Identifier: MIT OR GPL-2.0
#include "hid_bpf.h"
#include <bpf/bpf_helpers.h>
#include <bpf/bpf_tracing.h>
#include "params.h"

/* The kernel rounds every device's report buffer up to a multiple of 64 bytes. */
#define REPORT_BYTES 64

extern __u8 *hid_bpf_get_data(struct hid_bpf_ctx *ctx, unsigned int offset, const size_t rdwr_buf_size) __ksym;

struct layout {
	__u32 report_id;
	__u32 x_bit;
	__u32 x_size;
	__u32 y_bit;
	__u32 y_size;
	__s32 x_minimum;
	__s32 x_maximum;
	__s32 y_minimum;
	__s32 y_maximum;
};

/* Frozen at load, so the verifier treats the report layout as constants, like the fixed offsets in udev-hid-bpf's programs. */
const volatile struct layout layout = {};

struct {
	__uint(type, BPF_MAP_TYPE_ARRAY);
	__uint(max_entries, 1);
	/* By size, so libbpf-cargo skips the type: it derives Default, which large arrays lack. */
	__uint(key_size, sizeof(__u32));
	__uint(value_size, sizeof(struct params));
} params SEC(".maps");

struct {
	__uint(type, BPF_MAP_TYPE_ARRAY);
	__uint(max_entries, 1);
	__type(key, __u32);
	__type(value, struct stats);
} stats SEC(".maps");

__u64 last_ns;
__s64 carry_x;
__s64 carry_y;

static const struct params *accel_params(void)
{
	__u32 zero = 0;

	return bpf_map_lookup_elem(&params, &zero);
}

#include "accel.h"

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

SEC("struct_ops/hid_device_event")
int BPF_PROG(mousecurve_event, struct hid_bpf_ctx *hctx, enum hid_report_type type, __u64 source)
{
	__u32 zero = 0;
	__u8 *data = hid_bpf_get_data(hctx, 0, REPORT_BYTES);
	const struct params *p = accel_params();

	if (type != HID_INPUT_REPORT || !data || !p)
		return 0;
	if (layout.report_id && data[0] != layout.report_id)
		return 0;

	__s32 dx = get_field(data, layout.x_bit, layout.x_size);
	__s32 dy = get_field(data, layout.y_bit, layout.y_size);
	if (!dx && !dy)
		return 0;

	__u64 now = bpf_ktime_get_ns();
	__u64 elapsed = last_ns ? now - last_ns : p->time_max_ns;
	last_ns = now;

	__s64 x, y;
	__u64 speed = accelerate(p, dx, dy, elapsed, &x, &y);
	struct stats *s = bpf_map_lookup_elem(&stats, &zero);
	if (s) {
		s->reports++;
		s->speed_q16 = speed;
	}
	if (!p->active)
		return 0;

	set_field(data, layout.x_bit, layout.x_size, accel_take(x, &carry_x, layout.x_minimum, layout.x_maximum));
	set_field(data, layout.y_bit, layout.y_size, accel_take(y, &carry_y, layout.y_minimum, layout.y_maximum));
	return 0;
}

SEC(".struct_ops.link")
struct hid_bpf_ops mousecurve = {
	.hid_device_event = (void *)mousecurve_event,
};

char _license[] SEC("license") = "Dual MIT/GPL";
