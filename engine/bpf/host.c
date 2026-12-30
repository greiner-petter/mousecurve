#include "report.h"

const __u64 mousecurve_sizes[] = {
	sizeof(struct params), sizeof(struct mouse_id), sizeof(struct mouse),
	sizeof(struct stats),  sizeof(struct layout),	sizeof(struct mouse_state),
};

__u64 mousecurve_report(const struct params *p, const struct mouse *mouse, struct mouse_state *state,
			const struct layout *layout, __u8 *report, __u64 now_ns)
{
	return accelerate_report(p, mouse, state, layout, report, now_ns);
}
