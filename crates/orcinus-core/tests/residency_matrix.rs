use chrono::{Duration, TimeZone, Utc};
use orcinus_core::residency::{BlockReason, Decision, OrgResidency, Waiver, decide_provider};
use orcinus_core::zdr::{ProviderZdrMetadata, Region, ZdrStatus};
use proptest::prelude::*;
use uuid::Uuid;

fn fixed_now() -> chrono::DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, 6, 12, 0, 0).unwrap()
}

fn valid_waiver() -> Waiver {
    Waiver {
        signed_by: Uuid::new_v4(),
        signed_at: fixed_now() - Duration::minutes(5),
    }
}

#[test]
fn decision_matrix_eu_org_exhaustive() {
    let now = fixed_now();
    let w = valid_waiver();
    let future_waiver = Waiver {
        signed_by: Uuid::new_v4(),
        signed_at: now + Duration::seconds(1),
    };
    let nil_signer_waiver = Waiver {
        signed_by: Uuid::nil(),
        signed_at: now - Duration::minutes(1),
    };

    // Row 1: metadata None -> always Block(MissingMetadata)
    assert_eq!(
        decide_provider(OrgResidency::Eu, None, None, now),
        Decision::Block(BlockReason::MissingMetadata)
    );
    assert_eq!(
        decide_provider(OrgResidency::Eu, None, Some(&w), now),
        Decision::Block(BlockReason::MissingMetadata)
    );

    // Row 2: Unknown / NonEu without waiver -> Block(NonEuRegion)
    for region in [
        Region::Unknown,
        Region::NonEu("us-east-1".into()),
        Region::parse("mars-west-1"),
        Region::parse("eu-west-2"),    // UK (non-EU)
        Region::parse("eu-central-2"), // Switzerland (non-EU)
    ] {
        for zdr in [ZdrStatus::PlatformManagedZdr, ZdrStatus::ByoKeyUnverified] {
            let meta = ProviderZdrMetadata {
                region: region.clone(),
                zdr_status: zdr,
            };
            assert_eq!(
                decide_provider(OrgResidency::Eu, Some(&meta), None, now),
                Decision::Block(BlockReason::NonEuRegion),
                "expected NonEuRegion for {region:?}/{zdr:?}"
            );
        }
    }

    // Row 3: EU + ByoKeyUnverified without waiver -> Block(ZdrUnverified)
    for region in [Region::EuCentral1, Region::OtherEu("eu-west-1".into())] {
        let meta = ProviderZdrMetadata {
            region,
            zdr_status: ZdrStatus::ByoKeyUnverified,
        };
        assert_eq!(
            decide_provider(OrgResidency::Eu, Some(&meta), None, now),
            Decision::Block(BlockReason::ZdrUnverified)
        );
    }

    // Row 4: EU + PlatformManagedZdr -> Allow
    for region in [
        Region::EuCentral1,
        Region::OtherEu("eu-west-1".into()),
        Region::parse("eu-central-1"),
        Region::parse("eu-north-1"),
    ] {
        let meta = ProviderZdrMetadata {
            region,
            zdr_status: ZdrStatus::PlatformManagedZdr,
        };
        assert_eq!(
            decide_provider(OrgResidency::Eu, Some(&meta), None, now),
            Decision::Allow
        );
        assert_eq!(
            decide_provider(OrgResidency::Eu, Some(&meta), Some(&w), now),
            Decision::Allow
        );
    }

    // Row 5: non-EU or BYO + valid waiver -> AllowWithWaiver
    for meta in [
        ProviderZdrMetadata {
            region: Region::NonEu("us-east-1".into()),
            zdr_status: ZdrStatus::PlatformManagedZdr,
        },
        ProviderZdrMetadata {
            region: Region::Unknown,
            zdr_status: ZdrStatus::ByoKeyUnverified,
        },
        ProviderZdrMetadata {
            region: Region::EuCentral1,
            zdr_status: ZdrStatus::ByoKeyUnverified,
        },
    ] {
        assert_eq!(
            decide_provider(OrgResidency::Eu, Some(&meta), Some(&w), now),
            Decision::AllowWithWaiver(w.clone())
        );

        // Row 6: invalid waiver (future signed_at or nil signer) -> Block(InvalidWaiver)
        assert_eq!(
            decide_provider(OrgResidency::Eu, Some(&meta), Some(&future_waiver), now),
            Decision::Block(BlockReason::InvalidWaiver)
        );
        assert_eq!(
            decide_provider(OrgResidency::Eu, Some(&meta), Some(&nil_signer_waiver), now),
            Decision::Block(BlockReason::InvalidWaiver)
        );
    }
}

#[test]
fn decision_matrix_other_org() {
    let now = fixed_now();
    assert_eq!(
        decide_provider(OrgResidency::Other, None, None, now),
        Decision::Block(BlockReason::MissingMetadata)
    );
    let meta = ProviderZdrMetadata {
        region: Region::NonEu("us-west-2".into()),
        zdr_status: ZdrStatus::ByoKeyUnverified,
    };
    assert_eq!(
        decide_provider(OrgResidency::Other, Some(&meta), None, now),
        Decision::Allow
    );
}

#[test]
fn region_and_db_str_conversions_handle_all_variants() {
    let now = fixed_now();
    // Boundary: waiver signed_at == now is valid (AllowWithWaiver, not InvalidWaiver)
    let exact_waiver = Waiver {
        signed_by: Uuid::new_v4(),
        signed_at: now,
    };
    assert_eq!(
        decide_provider(
            OrgResidency::Eu,
            Some(&ProviderZdrMetadata {
                region: Region::Unknown,
                zdr_status: ZdrStatus::ByoKeyUnverified,
            }),
            Some(&exact_waiver),
            now,
        ),
        Decision::AllowWithWaiver(exact_waiver)
    );

    assert_eq!(Region::EuCentral1.as_str(), "eu-central-1");
    assert_eq!(Region::OtherEu("eu-north-1".into()).as_str(), "eu-north-1");
    assert_eq!(Region::NonEu("us-east-1".into()).as_str(), "us-east-1");
    assert_eq!(Region::Unknown.as_str(), "unknown");

    for r in [
        "eu-west-2",
        "eu-central-2",
        "us-east-1",
        "ap-south-1",
        "ca-central-1",
        "sa-east-1",
        "me-south-1",
        "af-south-1",
        "il-central-1",
    ] {
        assert_eq!(
            Region::parse(r),
            Region::NonEu(r.into()),
            "expected NonEu for {r}"
        );
    }
    assert_eq!(Region::parse("mars-west-1"), Region::Unknown);

    assert_eq!(
        ZdrStatus::from_db_str("platform_managed_zdr"),
        Some(ZdrStatus::PlatformManagedZdr)
    );
    assert_eq!(
        ZdrStatus::from_db_str("byo_key_unverified"),
        Some(ZdrStatus::ByoKeyUnverified)
    );
    assert_eq!(ZdrStatus::from_db_str("invalid"), None);
    assert_eq!(
        ZdrStatus::PlatformManagedZdr.as_db_str(),
        "platform_managed_zdr"
    );
    assert_eq!(
        ZdrStatus::ByoKeyUnverified.as_db_str(),
        "byo_key_unverified"
    );

    assert_eq!(OrgResidency::from_db_str("eu"), Some(OrgResidency::Eu));
    assert_eq!(
        OrgResidency::from_db_str("other"),
        Some(OrgResidency::Other)
    );
    assert_eq!(OrgResidency::from_db_str("mars"), None);
    assert_eq!(OrgResidency::Eu.as_db_str(), "eu");
    assert_eq!(OrgResidency::Other.as_db_str(), "other");
}

proptest! {
    #[test]
    fn no_allow_when_metadata_is_none(
        is_eu in any::<bool>(),
        has_waiver in any::<bool>(),
        signer_bytes in any::<[u8; 16]>(),
        offset_secs in -1_000_000i64..1_000_000i64,
    ) {
        let now = fixed_now();
        let org = if is_eu { OrgResidency::Eu } else { OrgResidency::Other };
        let waiver = if has_waiver {
            Some(Waiver {
                signed_by: Uuid::from_bytes(signer_bytes),
                signed_at: now + Duration::seconds(offset_secs),
            })
        } else {
            None
        };
        let decision = decide_provider(org, None, waiver.as_ref(), now);
        prop_assert_eq!(decision, Decision::Block(BlockReason::MissingMetadata));
    }
}
