use proptest::prelude::*;
use uggla_core::policy::{
    EnterprisePolicyLock, LocalSurfaceSettings, Locked, Surface, may_enable, may_use_surface,
};

fn arb_surface() -> impl Strategy<Value = Surface> {
    prop_oneof![
        Just(Surface::LocalPc),
        Just(Surface::ChromeExt),
        Just(Surface::UnverifiedMarketplace),
        Just(Surface::CloudStt),
        Just(Surface::WindowsGuest),
        Just(Surface::MacosGuest),
        Just(Surface::GuestGpu),
    ]
}

fn arb_policy_lock() -> impl Strategy<Value = EnterprisePolicyLock> {
    (
        any::<bool>(),
        any::<bool>(),
        any::<bool>(),
        any::<bool>(),
        any::<bool>(),
        any::<bool>(),
        any::<bool>(),
    )
        .prop_map(
            |(
                disable_local_pc,
                disable_chrome_ext,
                require_verified_marketplace,
                disable_cloud_stt,
                disable_windows_guest,
                disable_macos_guest,
                disable_guest_gpu,
            )| {
                EnterprisePolicyLock {
                    disable_local_pc,
                    disable_chrome_ext,
                    require_verified_marketplace,
                    disable_cloud_stt,
                    disable_windows_guest,
                    disable_macos_guest,
                    disable_guest_gpu,
                }
            },
        )
}

fn arb_local_settings() -> impl Strategy<Value = LocalSurfaceSettings> {
    (
        any::<bool>(),
        any::<bool>(),
        any::<bool>(),
        any::<bool>(),
        any::<bool>(),
        any::<bool>(),
    )
        .prop_map(
            |(
                local_pc_enabled,
                chrome_ext_enabled,
                cloud_stt_enabled,
                windows_guest_enabled,
                macos_guest_enabled,
                guest_gpu_enabled,
            )| LocalSurfaceSettings {
                local_pc_enabled,
                chrome_ext_enabled,
                cloud_stt_enabled,
                windows_guest_enabled,
                macos_guest_enabled,
                guest_gpu_enabled,
            },
        )
}

const fn is_surface_locked(lock: &EnterprisePolicyLock, surface: Surface) -> bool {
    match surface {
        Surface::LocalPc => lock.disable_local_pc,
        Surface::ChromeExt => lock.disable_chrome_ext,
        Surface::UnverifiedMarketplace => lock.require_verified_marketplace,
        Surface::CloudStt => lock.disable_cloud_stt,
        Surface::WindowsGuest => lock.disable_windows_guest,
        Surface::MacosGuest => lock.disable_macos_guest,
        Surface::GuestGpu => lock.disable_guest_gpu,
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]

    #[test]
    fn enterprise_policy_lock_never_allows_enabling_locked_surface(
        lock in arb_policy_lock(),
        surface in arb_surface(),
        settings in arb_local_settings(),
        user_opted_in in any::<bool>(),
    ) {
        let locked = is_surface_locked(&lock, surface);

        if locked {
            prop_assert_eq!(may_enable(&lock, surface), Err(Locked));
            prop_assert_eq!(may_use_surface(&lock, surface, user_opted_in), Err(Locked));
            prop_assert!(!settings.is_enabled(surface, &lock));
        } else {
            prop_assert_eq!(may_enable(&lock, surface), Ok(()));
            prop_assert_eq!(may_use_surface(&lock, surface, user_opted_in), Ok(user_opted_in));
        }

        // Unverified marketplace is never locally enabled even when unlocked.
        if matches!(surface, Surface::UnverifiedMarketplace) {
            prop_assert!(!settings.is_enabled(surface, &lock));
        }
    }
}
