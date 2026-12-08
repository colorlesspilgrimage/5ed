/*
 * The 5ed executable is this one translation unit. The order is the
 * dependency order, so no layer needs prototypes for the layer before it:
 * base, the platform layer (defines the system_* functions that core and
 * custom call), core (defines the functions that custom calls), custom.
 */

// TOP

#include "base/5ed_base.cpp"
#include "platform/linux/linux_5ed.cpp"
#include "core/5ed_app_target.cpp"
#include "custom/5ed_default_bindings.cpp"

// BOTTOM
