use std::collections::BTreeSet;

use orcinus_redactor::classes::SensitiveClass;
use orcinus_redactor::redact::PrivacyRedactor;
use orcinus_sandbox::guest_catalog::{GuestCatalog, GuestImageVerifier};
use proptest::prelude::*;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn redactor_never_leaves_injected_emails_or_ssn_in_hosted_payload(
        user in "[a-z]{3,10}",
        domain in "[a-z]{3,8}",
        a in 100u16..999,
        b in 10u16..99,
        c in 1000u16..9999,
    ) {
        let classes: BTreeSet<SensitiveClass> = [
            SensitiveClass::Emails,
            SensitiveClass::Ids,
            SensitiveClass::Secrets,
        ]
        .into_iter()
        .collect();
        let email = format!("{user}@{domain}.example");
        let ssn = format!("{a}-{b}-{c}");
        let input = format!("contact {email} with tax id {ssn}");

        let redactor = PrivacyRedactor::new(classes, Vec::new());
        let res = redactor.redact_for_hosted_llm(&input);
        prop_assert!(!res.redacted_text.contains(&email));
        prop_assert!(!res.redacted_text.contains(&ssn));
        prop_assert!(redactor.assert_clean_for_hosted(&res.redacted_text).is_ok());
    }

    #[test]
    fn guest_catalog_refuses_path_traversal_slugs(bad in "\\.\\./[a-z]{1,8}") {
        let key = ed25519_dalek::SigningKey::from_bytes(&[0x13u8; 32]);
        let verifier = GuestImageVerifier::new(key.verifying_key(), "/tmp/orcinus-prop-cache");
        let cat = orcinus_sandbox::guest_catalog::sign_guest_catalog(
            GuestCatalog {
                version: 1,
                images: vec![],
                signature: vec![],
            },
            &key,
        );
        prop_assert!(verifier.install_verified_bytes(&cat, &bad, "0.7.0", "oci", b"x").is_err());
    }
}
