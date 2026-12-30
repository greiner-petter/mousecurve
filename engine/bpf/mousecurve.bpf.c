#include "hid_bpf.h"
#include <bpf/bpf_helpers.h>
#include <bpf/bpf_tracing.h>
#include "report.h"

/* The kernel rounds every device's report buffer up to a multiple of 64 bytes. */
#define REPORT_BYTES 64

extern __u8 *hid_bpf_get_data(struct hid_bpf_ctx *ctx, unsigned int offset, const size_t rdwr_buf_size) __ksym;

/* Constant, because the verifier rejects report offsets it does not know. */
const volatile struct layout layout = {};
const volatile struct mouse_id mouse_id = {};

struct {
	__uint(type, BPF_MAP_TYPE_ARRAY);
	__uint(max_entries, 1);
	/* By size, because libbpf-cargo derives Default for named types, which large arrays lack. */
	__uint(key_size, sizeof(__u32));
	__uint(value_size, sizeof(struct params));
} params SEC(".maps");

struct {
	__uint(type, BPF_MAP_TYPE_HASH);
	__uint(max_entries, MAX_MICE);
	__type(key, struct mouse_id);
	__type(value, struct mouse);
} mice SEC(".maps");

struct {
	__uint(type, BPF_MAP_TYPE_ARRAY);
	__uint(max_entries, 1);
	__type(key, __u32);
	__type(value, struct stats);
} stats SEC(".maps");

struct mouse_state state;

static struct mouse mouse_settings(void)
{
	struct mouse_id id = { .vendor = mouse_id.vendor, .product = mouse_id.product };
	const struct mouse *found = bpf_map_lookup_elem(&mice, &id);
	struct mouse defaults = { .dpi_factor_q24 = ONE_Q24, .enabled = 1 };

	return found ? *found : defaults;
}

static void record_speed(__u64 speed_q16)
{
	__u32 key = 0;
	struct stats *found = bpf_map_lookup_elem(&stats, &key);

	if (!found || !speed_q16)
		return;
	__sync_fetch_and_add(&found->reports, 1);
	found->speed_q16 = speed_q16;
}

SEC("struct_ops/hid_device_event")
int BPF_PROG(mousecurve_event, struct hid_bpf_ctx *hid, enum hid_report_type type, __u64 source)
{
	__u32 key = 0;
	const struct params *p = bpf_map_lookup_elem(&params, &key);
	__u8 *report = hid_bpf_get_data(hid, 0, REPORT_BYTES);

	if (type != HID_INPUT_REPORT || !report || !p || !p->active)
		return 0;
	if (layout.report_id && report[0] != layout.report_id)
		return 0;

	struct mouse mouse = mouse_settings();

	if (mouse.enabled)
		record_speed(accelerate_report(p, &mouse, &state, &layout, report, bpf_ktime_get_ns()));
	return 0;
}

SEC(".struct_ops.link")
struct hid_bpf_ops mousecurve = {
	.hid_device_event = (void *)mousecurve_event,
};

char _license[] SEC("license") = "Dual MIT/GPL";
