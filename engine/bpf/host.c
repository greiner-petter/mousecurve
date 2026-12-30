// SPDX-License-Identifier: MIT OR GPL-2.0
/* The BPF program's math built for the host, for engine/tests/accel.rs. */
#include "accel.h"

const __u64 mousecurve_sizes[] = {
	sizeof(struct params), sizeof(struct mouse_id), sizeof(struct mouse), sizeof(struct stats), sizeof(struct accel_state),
};

__u64 mousecurve_accelerate(const struct params *p, const struct mouse *m, struct accel_state *state, __s32 dx, __s32 dy,
			    __u64 elapsed_ns, __s64 *x, __s64 *y)
{
	accel_host_params = p;
	accel_host_state = state;
	return accelerate(p, m, dx, dy, elapsed_ns, x, y);
}

__s32 mousecurve_take(__s64 value_q16, __s64 *carry_q16, __s32 minimum, __s32 maximum)
{
	return accel_take(value_q16, carry_q16, minimum, maximum);
}

__s64 mousecurve_rested(__s64 carry_q16, __u64 elapsed_ns)
{
	return accel_rested(carry_q16, elapsed_ns);
}
