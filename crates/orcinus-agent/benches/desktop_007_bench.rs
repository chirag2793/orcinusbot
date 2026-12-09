use std::collections::BTreeSet;
use std::hint::black_box;

use criterion::{Criterion, criterion_group, criterion_main};
use orcinus_redactor::classes::SensitiveClass;
use orcinus_redactor::redact::PrivacyRedactor;
use orcinus_stt::vad::{VadConfig, VadDetector};
use orcinus_stt::wer::word_error_rate;

fn bench_redactor_hosted_scrub(c: &mut Criterion) {
    let classes: BTreeSet<SensitiveClass> = [
        SensitiveClass::Names,
        SensitiveClass::Emails,
        SensitiveClass::Phones,
        SensitiveClass::Ids,
        SensitiveClass::Secrets,
        SensitiveClass::Paths,
    ]
    .into_iter()
    .collect();
    let redactor = PrivacyRedactor::new(classes, vec!["Alice Johnson".into()]);
    let sample = concat!(
        "Alice Johnson called +1 415-555-0192 from alice@acme.example regarding SSN 123-45-6789, ",
        "token sk-ant-secret998877665544, and path /home/alice/secrets/key.pem before deploy."
    );

    c.bench_function("redactor_hosted_scrub", |b| {
        b.iter(|| {
            let out = redactor.redact_for_hosted_llm(black_box(sample));
            black_box(out.redaction_count);
        });
    });
}

fn bench_stt_vad_and_wer(c: &mut Criterion) {
    let vad = VadDetector::new(VadConfig::default());
    let pcm = vec![0.2f32; 32_000];
    c.bench_function("stt_vad_and_wer", |b| {
        b.iter(|| {
            let frames = vad.detect_speech_frames(black_box(&pcm));
            let wer = word_error_rate("orcinus status report", "orcinus status report");
            black_box((frames, wer));
        });
    });
}

criterion_group!(benches, bench_redactor_hosted_scrub, bench_stt_vad_and_wer);
criterion_main!(benches);
