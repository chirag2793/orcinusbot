use std::env;
use std::fs;
use std::process::ExitCode;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use orcinus_receipts::{CosignBundle, SignedReceipt, verify_cosign_bundle, verify_signed_receipt};

fn parse_pubkey(raw: &[u8]) -> Result<[u8; 32], String> {
    if raw.len() == 32 {
        return raw.try_into().map_err(|_| "invalid length".to_string());
    }
    let s =
        std::str::from_utf8(raw).map_err(|_| "pubkey not valid UTF-8 or 32 bytes".to_string())?;
    let trimmed = s.trim();
    if let Some(body) = trimmed.strip_prefix("-----BEGIN PUBLIC KEY-----") {
        let b64: String = body
            .lines()
            .take_while(|l| !l.starts_with("-----END"))
            .collect();
        let der = STANDARD.decode(b64.trim()).map_err(|e| e.to_string())?;
        // RFC 8410 Ed25519 SPKI is 44 bytes (12-byte prefix + 32-byte key)
        if der.len() == 44 {
            return der[12..].try_into().map_err(|_| "bad spki".to_string());
        }
        return Err("unsupported PEM SPKI length".into());
    }
    if let Ok(hex_bytes) = hex::decode(trimmed)
        && hex_bytes.len() == 32
    {
        return hex_bytes.try_into().map_err(|_| "bad hex".into());
    }
    if let Ok(b64_bytes) = STANDARD.decode(trimmed)
        && b64_bytes.len() == 32
    {
        return b64_bytes.try_into().map_err(|_| "bad b64".into());
    }
    Err("expected 32-byte raw, 64-char hex, base64, or Ed25519 PEM public key".into())
}

fn run(args: Vec<String>) -> Result<String, String> {
    let mut receipt_path: Option<String> = None;
    let mut pubkey_path: Option<String> = None;
    let mut i = 1usize;
    while i < args.len() {
        match args[i].as_str() {
            "--pubkey" => {
                i += 1;
                pubkey_path = args.get(i).cloned();
            }
            arg if !arg.starts_with('-') && receipt_path.is_none() => {
                receipt_path = Some(arg.to_string());
            }
            other => return Err(format!("unknown argument: {other}")),
        }
        i += 1;
    }

    let receipt_path =
        receipt_path.ok_or("usage: receipt-verify <receipt.json> --pubkey <file>")?;
    let pubkey_path = pubkey_path.ok_or("missing --pubkey <file>")?;

    let pk_raw = fs::read(&pubkey_path).map_err(|e| format!("read pubkey: {e}"))?;
    let pubkey = parse_pubkey(&pk_raw)?;

    let doc = fs::read(&receipt_path).map_err(|e| format!("read receipt: {e}"))?;
    if let Ok(receipt) = serde_json::from_slice::<SignedReceipt>(&doc) {
        verify_signed_receipt(&receipt, &pubkey).map_err(|e| e.to_string())?;
        return Ok(format!(
            "OK run_id={} key_id={} entries={}",
            receipt.metadata.run_id,
            receipt.key_id,
            receipt.entries.len()
        ));
    }
    if let Ok(bundle) = serde_json::from_slice::<CosignBundle>(&doc) {
        let receipt = verify_cosign_bundle(&bundle, &pubkey).map_err(|e| e.to_string())?;
        return Ok(format!(
            "OK cosign_bundle run_id={} key_id={} entries={}",
            receipt.metadata.run_id,
            receipt.key_id,
            receipt.entries.len()
        ));
    }
    Err("unrecognized receipt or cosign bundle JSON format".into())
}

fn main() -> ExitCode {
    // nosemgrep: rust.lang.security.args.args -- CLI file-path operands; argv[0] is unused.
    match run(env::args().collect()) {
        Ok(msg) => {
            println!("{msg}");
            ExitCode::SUCCESS
        }
        Err(err) => {
            eprintln!("ERR {err}");
            ExitCode::FAILURE
        }
    }
}
