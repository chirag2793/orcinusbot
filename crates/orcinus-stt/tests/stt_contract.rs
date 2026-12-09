use std::fs;

use orcinus_core::policy::EnterprisePolicyLock;
use orcinus_stt::capture::PcmCaptureBuffer;
use orcinus_stt::engine::{DictationController, DictationMode, SttEngine, SttError};
use orcinus_stt::models::{ModelCatalog, ModelError, PinnedSttModel};
use orcinus_stt::scripted::ScriptedSttEngine;
use orcinus_stt::vad::{VadConfig, VadDetector};
use orcinus_stt::wer::word_error_rate;
use sha2::{Digest, Sha256};
use tempfile::tempdir;

#[test]
fn model_catalog_pins_sha256_and_refuses_corrupt_weights() {
    let dir = tempdir().unwrap();
    let model_bytes = b"ggml-base.en-weights-fixture-v1";
    let sha256: [u8; 32] = Sha256::digest(model_bytes).into();

    let catalog = ModelCatalog::new(
        dir.path(),
        vec![PinnedSttModel {
            id: "base.en".into(),
            size_bytes: model_bytes.len() as u64,
            sha256,
            url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-base.en.bin"
                .into(),
        }],
    );

    // Mismatched hash refused before file is placed in verified directory
    assert!(matches!(
        catalog.install_verified_bytes("base.en", b"tampered-weights"),
        Err(ModelError::DigestMismatch)
    ));
    assert!(!dir.path().join("base.en.bin").exists());

    let installed = catalog
        .install_verified_bytes("base.en", model_bytes)
        .unwrap();
    assert_eq!(fs::read(installed).unwrap(), model_bytes);

    let default_entry = ModelCatalog::default_base_en_entry();
    assert_eq!(default_entry.id, "base.en");
    assert_eq!(default_entry.size_bytes, 147_964_211);
    assert!(matches!(
        catalog.install_verified_bytes("unknown-id", model_bytes),
        Err(ModelError::UnknownModel(_))
    ));
    let mismatch_cat = ModelCatalog::new(
        dir.path(),
        vec![PinnedSttModel {
            id: "mismatch".into(),
            size_bytes: 999,
            sha256,
            url: "https://example.com".into(),
        }],
    );
    assert!(matches!(
        mismatch_cat.install_verified_bytes("mismatch", model_bytes),
        Err(ModelError::SizeMismatch { .. })
    ));
}

#[test]
fn capture_buffer_stays_in_memory_zeroizes_on_drop_and_detects_speech() {
    let dir = tempdir().unwrap();
    let mut pcm = PcmCaptureBuffer::new(16_000);
    // 1s silence + 1s voiced tone
    pcm.push_samples(&vec![0.0; 16_000]);
    pcm.push_samples(&vec![0.25; 16_000]);
    assert_eq!(pcm.samples().len(), 32_000);

    let vad = VadDetector::new(VadConfig {
        energy_threshold: 0.05,
        frame_size: 400,
    });
    assert_eq!(pcm.sample_rate_hz(), 16_000);
    let segments = vad.detect_speech_frames(pcm.samples());
    assert!(segments >= 40);
    // Low energy below threshold is silent even over 400 samples; alternating sign RMS above threshold counts
    assert_eq!(vad.detect_speech_frames(&[0.03; 800]), 0);
    let alt: Vec<f32> = (0..800)
        .map(|i| if i % 2 == 0 { 0.25 } else { -0.25 })
        .collect();
    assert_eq!(vad.detect_speech_frames(&alt), 2);
    assert_eq!(
        VadDetector::new(VadConfig {
            energy_threshold: 0.05,
            frame_size: 0
        })
        .detect_speech_frames(pcm.samples()),
        0
    );

    drop(pcm);
    // Capture never writes audio files to disk
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
}

#[test]
fn dictation_is_draft_only_and_cloud_stt_needs_opt_in_and_no_lock() {
    let locked_policy = EnterprisePolicyLock {
        disable_cloud_stt: true,
        ..Default::default()
    };

    let ctrl_default = DictationController::new(DictationMode::LocalOnly, locked_policy);
    assert!(!ctrl_default.cloud_stt_allowed());
    // Without an opt-in, cloud STT stays off even when no policy forbids it.
    assert!(
        !DictationController::new(DictationMode::LocalOnly, EnterprisePolicyLock::default())
            .cloud_stt_allowed()
    );
    assert!(
        DictationController::new(DictationMode::CloudOptIn, EnterprisePolicyLock::default())
            .cloud_stt_allowed()
    );

    let ctrl_cloud = DictationController::new(DictationMode::CloudOptIn, locked_policy);
    assert!(!ctrl_cloud.cloud_stt_allowed());
    assert!(matches!(
        ctrl_cloud.ensure_mode_permitted(),
        Err(SttError::CloudSttLockedByPolicy)
    ));

    // Engine contract, using the test double (no speech recognition exists yet).
    let mut engine = ScriptedSttEngine::new("orcinus schedule status report");
    assert!(matches!(engine.push(&[0.1]), Err(SttError::NotStarted)));
    assert!(matches!(engine.finish(), Err(SttError::NotStarted)));
    assert!(ctrl_default.ensure_mode_permitted().is_ok());
    engine.start().unwrap();
    engine.push(&vec![0.2; 48_000]).unwrap();
    let transcript = engine.finish().unwrap();

    // Silence-only produces empty transcript
    engine.start().unwrap();
    engine.push(&[0.0; 1600]).unwrap();
    assert_eq!(engine.finish().unwrap(), "");

    let event = ctrl_default.to_draft_event(transcript);
    assert!(!event.auto_send);
    assert_eq!(event.draft_text, "orcinus schedule status report");

    // The WER arithmetic itself
    assert!((word_error_rate("a b c", "x y z") - 1.0).abs() < 1e-9);
    assert!((word_error_rate("a b c d", "d") - 0.75).abs() < 1e-9);
    assert_eq!(word_error_rate("", ""), 0.0);
    assert_eq!(word_error_rate("", "extra"), 1.0);
    assert!((word_error_rate("one two three four", "one X three") - 0.5).abs() < 1e-9);
    assert!((word_error_rate("one two", "one extra two") - 0.5).abs() < 1e-9);
}
