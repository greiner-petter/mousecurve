// SPDX-License-Identifier: MIT OR GPL-2.0
/* The BPF program's math built for the host, for engine/tests/accel.rs. */
#include "params.h"

static const struct params *current;

static const struct params *accel_params(void)
{
	return current;
}

#include "accel.h"

__u64 mousecurve_accelerate(const struct params *p, __s32 dx, __s32 dy, __u64 elapsed_ns, __s64 *x, __s64 *y)
{
	current = p;
	return accelerate(p, dx, dy, elapsed_ns, x, y);
}

__s32 mousecurve_take(__s64 value_q16, __s64 *carry_q16, __s32 minimum, __s32 maximum)
{
	return accel_take(value_q16, carry_q16, minimum, maximum);
}
