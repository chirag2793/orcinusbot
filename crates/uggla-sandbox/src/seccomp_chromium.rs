//! Seccomp profile for guests that run Chromium with its own process sandbox enabled
//! (`T001` / `R3`).
//!
//! # Why a custom profile at all
//!
//! Chromium isolates its renderers with Linux user namespaces (`clone`/`unshare` with
//! `CLONE_NEWUSER`, then `chroot`). Docker's default profile only allows those calls with
//! `CAP_SYS_ADMIN` or `CAP_SYS_CHROOT`, which a guest must not hold (`cap_drop: ALL`), so
//! under the default profile the browser cannot start its sandbox. The alternative,
//! `--no-sandbox`, is forbidden (FR-001): one renderer exploit would then land directly in the
//! guest's process.
//!
//! # How the profile is built
//!
//! `seccomp_chromium.json` is Docker's own default profile
//! (<https://github.com/moby/profiles/blob/main/seccomp/default.json>, Apache-2.0), changed in
//! exactly two ways:
//!
//! 1. **Added**, unconditionally allowed: `clone`, `unshare`, `setns`, `chroot`. These are the
//!    calls the browser sandbox needs, without requiring the capabilities.
//! 2. **Removed**: the default's kernel-version rule that allows `ptrace` and
//!    `process_vm_readv/writev`, so they stay blocked.
//!
//! Starting from the maintained default, rather than a hand-written allowlist, keeps the
//! hundreds of ordinary syscalls (`bind`, `listen`, `accept4`, `statfs`, `rseq`, ...) that a
//! whitelist built from scratch silently misses. `mount`, `umount2`, `pivot_root`, `bpf`,
//! `kexec_load`, `init_module` and the like remain denied.
//!
//! # Residual risk
//!
//! Allowing unprivileged user namespaces widens the kernel attack surface available to a
//! process that has already escaped a renderer. It is accepted here, scoped to the browser
//! guest, and covered by `cap_drop: ALL`, `no-new-privileges`, a read-only root, `network:
//! none` and the per-guest quotas. Microvm isolation replaces this for untrusted tenants
//! (Constitution III, 008).

pub const CHROMIUM_SECCOMP_PROFILE_JSON: &str = include_str!("seccomp_chromium.json");

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    fn allowed_unconditionally(profile: &Value, name: &str) -> bool {
        profile["syscalls"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|r| r["action"] == "SCMP_ACT_ALLOW")
            .filter(|r| r.get("args").is_none() && r.get("includes").is_none())
            .filter(|r| r.get("excludes").is_none())
            .any(|r| {
                r["names"]
                    .as_array()
                    .is_some_and(|n| n.iter().any(|v| v == name))
            })
    }

    #[test]
    fn profile_is_valid_json_with_a_deny_default() {
        let p: Value = serde_json::from_str(CHROMIUM_SECCOMP_PROFILE_JSON).unwrap();
        assert_eq!(p["defaultAction"], "SCMP_ACT_ERRNO");
    }

    #[test]
    fn allows_what_chromiums_namespace_sandbox_and_the_guest_need() {
        let p: Value = serde_json::from_str(CHROMIUM_SECCOMP_PROFILE_JSON).unwrap();
        for name in ["clone", "unshare", "setns", "chroot"] {
            assert!(allowed_unconditionally(&p, name), "{name} must be allowed");
        }
        // The guest's own proxy bridge and channel need these; a from-scratch allowlist once
        // missed them and the guest died at start-up.
        for name in [
            "bind",
            "listen",
            "accept4",
            "connect",
            "epoll_wait",
            "statfs",
        ] {
            assert!(allowed_unconditionally(&p, name), "{name} must be allowed");
        }
    }

    #[test]
    fn keeps_the_dangerous_syscalls_denied() {
        let p: Value = serde_json::from_str(CHROMIUM_SECCOMP_PROFILE_JSON).unwrap();
        for name in [
            "mount",
            "umount2",
            "pivot_root",
            "kexec_load",
            "kexec_file_load",
            "init_module",
            "finit_module",
            "delete_module",
            "reboot",
            "swapon",
            "open_by_handle_at",
            "ptrace",
            "process_vm_readv",
            "process_vm_writev",
        ] {
            assert!(
                !allowed_unconditionally(&p, name),
                "{name} must not be allowed without a capability"
            );
        }
    }
}
