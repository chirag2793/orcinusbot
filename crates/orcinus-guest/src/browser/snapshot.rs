use orcinus_sandbox::cdp::{AxSnapshot, CdpBridge, CdpError};

pub fn validate_and_record_snapshot(
    cdp: &mut CdpBridge,
    page_id: &str,
    frames: &[String],
    raw_ax_json: &[u8],
) -> Result<AxSnapshot, CdpError> {
    cdp.ingest_snapshot(page_id, frames, raw_ax_json)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_snapshot_via_bridge() {
        let mut bridge = CdpBridge::new();
        let raw = serde_json::to_vec(&serde_json::json!({
            "nodes": [
                {"backendDOMNodeId": 1, "frameId": "f1", "role": {"value": "button"}, "name": {"value": "Go"}, "ignored": false}
            ]
        }))
        .unwrap();
        let snap = validate_and_record_snapshot(&mut bridge, "p1", &["f1".into()], &raw).unwrap();
        assert_eq!(snap.version, 1);
    }
}
