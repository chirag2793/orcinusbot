use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use axum::Router;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::IntoResponse;
use axum::routing::post;
use base64::Engine;
use base64::engine::general_purpose::STANDARD as B64;
use chacha20poly1305::aead::{Aead, KeyInit};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use orcinus_vault::{AwsKmsBackend, AwsKmsConfig, SecretsBackend, VaultError, generate_dek};
use rand::RngCore;
use serde_json::{Value, json};
use tokio::net::TcpListener;
use uuid::Uuid;

#[derive(Clone)]
struct MockKmsState {
    key_bytes: [u8; 32],
    outage: Arc<AtomicBool>,
}

fn amz_json_resp(status: StatusCode, body: Value) -> impl IntoResponse {
    (
        status,
        [(header::CONTENT_TYPE, "application/x-amz-json-1.1")],
        body.to_string(),
    )
}

async fn handle_kms(
    State(state): State<MockKmsState>,
    headers: HeaderMap,
    raw_body: String,
) -> impl IntoResponse {
    if state.outage.load(Ordering::SeqCst) {
        return amz_json_resp(
            StatusCode::SERVICE_UNAVAILABLE,
            json!({
                "__type": "KMSInternalException",
                "message": "simulated KMS outage"
            }),
        );
    }

    let body: Value = serde_json::from_str(&raw_body).unwrap_or(Value::Null);
    let target = headers
        .get("x-amz-target")
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default();

    let cipher = XChaCha20Poly1305::new_from_slice(&state.key_bytes).unwrap();
    let ctx_str = serde_json::to_string(
        body.get("EncryptionContext")
            .unwrap_or(&Value::Object(Default::default())),
    )
    .unwrap();

    match target {
        "TrentService.Encrypt" => {
            let pt_b64 = body["Plaintext"].as_str().unwrap();
            let pt = B64.decode(pt_b64).unwrap();
            let mut nonce = [0u8; 24];
            rand::thread_rng().fill_bytes(&mut nonce);
            let mut payload = ctx_str.as_bytes().to_vec();
            payload.push(0);
            payload.extend_from_slice(&pt);
            let ct = cipher
                .encrypt(XNonce::from_slice(&nonce), payload.as_slice())
                .unwrap();
            let mut blob = nonce.to_vec();
            blob.extend_from_slice(&ct);
            amz_json_resp(
                StatusCode::OK,
                json!({
                    "CiphertextBlob": B64.encode(blob),
                    "KeyId": body["KeyId"].as_str().unwrap_or("arn:aws:kms:eu-central-1:111111111111:key/mock")
                }),
            )
        }
        "TrentService.Decrypt" => {
            let ct_b64 = body["CiphertextBlob"].as_str().unwrap();
            let blob = B64.decode(ct_b64).unwrap();
            if blob.len() < 24 {
                return amz_json_resp(
                    StatusCode::BAD_REQUEST,
                    json!({"__type": "InvalidCiphertextException", "message": "bad blob"}),
                );
            }
            let (nonce, ct) = blob.split_at(24);
            let Ok(plain) = cipher.decrypt(XNonce::from_slice(nonce), ct) else {
                return amz_json_resp(
                    StatusCode::BAD_REQUEST,
                    json!({"__type": "InvalidCiphertextException", "message": "decrypt fail"}),
                );
            };
            let sep = plain.iter().position(|&b| b == 0).unwrap();
            let stored_ctx = std::str::from_utf8(&plain[..sep]).unwrap();
            if stored_ctx != ctx_str {
                return amz_json_resp(
                    StatusCode::BAD_REQUEST,
                    json!({"__type": "InvalidCiphertextException", "message": "context mismatch"}),
                );
            }
            amz_json_resp(
                StatusCode::OK,
                json!({
                    "Plaintext": B64.encode(&plain[sep + 1..]),
                    "KeyId": "arn:aws:kms:eu-central-1:111111111111:key/mock"
                }),
            )
        }
        "TrentService.DescribeKey" => amz_json_resp(
            StatusCode::OK,
            json!({
                "KeyMetadata": {
                    "KeyId": body["KeyId"].as_str().unwrap_or("mock"),
                    "KeyState": "Enabled"
                }
            }),
        ),
        _ => amz_json_resp(
            StatusCode::BAD_REQUEST,
            json!({"__type": "UnknownOperationException", "message": target}),
        ),
    }
}

#[tokio::test]
async fn aws_kms_backend_wrap_unwrap_and_fail_closed_on_outage() {
    let outage = Arc::new(AtomicBool::new(false));
    let state = MockKmsState {
        key_bytes: [0x77u8; 32],
        outage: Arc::clone(&outage),
    };
    let app = Router::new().route("/", post(handle_kms)).with_state(state);
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });

    let backend = AwsKmsBackend::new(AwsKmsConfig {
        region: "eu-central-1".into(),
        endpoint_url: Some(format!("http://{addr}")),
        access_key_id: Some("test".into()),
        secret_access_key: Some("test".into()),
        session_token: None,
    })
    .expect("init KMS backend");

    let dek = generate_dek();
    let mut ctx = BTreeMap::new();
    ctx.insert("org_id".into(), Uuid::new_v4().to_string());
    let key_arn = "arn:aws:kms:eu-central-1:111111111111:key/app-kek";

    let wrapped = backend
        .wrap_dek(key_arn, &dek, &ctx)
        .await
        .expect("KMS wrap");
    let unwrapped = backend
        .unwrap_dek(key_arn, &wrapped, &ctx)
        .await
        .expect("KMS unwrap");
    assert_eq!(unwrapped.as_bytes(), dek.as_bytes());
    backend
        .destroy_key(key_arn, Uuid::new_v4())
        .await
        .expect("KMS destroy_key");

    // Wrong encryption context fails closed
    let mut bad_ctx = ctx.clone();
    bad_ctx.insert("org_id".into(), Uuid::new_v4().to_string());
    assert!(
        backend
            .unwrap_dek(key_arn, &wrapped, &bad_ctx)
            .await
            .is_err()
    );

    // Simulate KMS outage -> must fail closed with BackendUnavailable (no plaintext fallback!)
    outage.store(true, Ordering::SeqCst);
    let wrap_err = backend.wrap_dek(key_arn, &dek, &ctx).await.unwrap_err();
    assert!(matches!(wrap_err, VaultError::BackendUnavailable(_)));

    let unwrap_err = backend
        .unwrap_dek(key_arn, &wrapped, &ctx)
        .await
        .unwrap_err();
    assert!(matches!(unwrap_err, VaultError::BackendUnavailable(_)));

    let destroy_err = backend
        .destroy_key(key_arn, Uuid::new_v4())
        .await
        .unwrap_err();
    assert!(matches!(destroy_err, VaultError::BackendUnavailable(_)));
}

#[tokio::test]
#[ignore = "requires localstack KMS container or ORCINUS_LOCALSTACK_KMS_URL"]
async fn aws_kms_backend_live_localstack_roundtrip() {
    let endpoint = std::env::var("ORCINUS_LOCALSTACK_KMS_URL")
        .unwrap_or_else(|_| "http://127.0.0.1:4566".to_string());
    let key_arn = std::env::var("ORCINUS_LOCALSTACK_KMS_KEY_ID")
        .unwrap_or_else(|_| "alias/orcinus-test".to_string());
    let backend = AwsKmsBackend::new(AwsKmsConfig {
        region: "eu-central-1".into(),
        endpoint_url: Some(endpoint),
        access_key_id: Some("test".into()),
        secret_access_key: Some("test".into()),
        session_token: None,
    })
    .expect("init localstack KMS backend");

    let dek = generate_dek();
    let mut ctx = BTreeMap::new();
    ctx.insert("org_id".into(), Uuid::new_v4().to_string());
    let wrapped = backend.wrap_dek(&key_arn, &dek, &ctx).await.unwrap();
    let unwrapped = backend.unwrap_dek(&key_arn, &wrapped, &ctx).await.unwrap();
    assert_eq!(unwrapped.as_bytes(), dek.as_bytes());
}
