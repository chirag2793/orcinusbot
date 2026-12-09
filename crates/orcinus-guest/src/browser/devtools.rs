use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

#[must_use]
pub fn extract_html_title(html: &str) -> Option<String> {
    let lower = html.to_ascii_lowercase();
    let start = lower.find("<title>")? + "<title>".len();
    let rel_end = lower[start..].find("</title>")?;
    Some(html[start..start + rel_end].trim().to_string())
}

/// Parses interactive controls (`button`, `a`, `input`, `textarea`, `select`) and visible headings
/// into CDP `Accessibility.getFullAXTree` JSON accepted by [`orcinus_sandbox::cdp::CdpBridge`].
#[must_use]
pub fn build_cdp_ax_json(html: &str, frame_id: &str) -> Vec<u8> {
    let mut nodes: Vec<serde_json::Value> = Vec::new();
    let mut next_id = 100i64;
    let lower = html.to_ascii_lowercase();

    for (tag, role) in [
        ("<button", "button"),
        ("<a ", "link"),
        ("<a\t", "link"),
        ("<input", "textbox"),
        ("<textarea", "textbox"),
        ("<select", "combobox"),
        ("<h1", "heading"),
        ("<h2", "heading"),
        ("<p", "paragraph"),
    ] {
        let mut search_from = 0usize;
        while let Some(rel) = lower[search_from..].find(tag) {
            let start = search_from + rel;
            let Some(gt_rel) = lower[start..].find('>') else {
                break;
            };
            let tag_close = start + gt_rel + 1;
            let end_tag = format!("</{}", tag[1..].trim());
            let inner_text = if let Some(c_rel) = lower[tag_close..].find(&end_tag) {
                strip_tags(&html[tag_close..tag_close + c_rel])
            } else {
                extract_attr(&html[start..tag_close], "name")
                    .or_else(|| extract_attr(&html[start..tag_close], "placeholder"))
                    .or_else(|| extract_attr(&html[start..tag_close], "id"))
                    .unwrap_or_default()
            };
            nodes.push(serde_json::json!({
                "backendDOMNodeId": next_id,
                "frameId": frame_id,
                "role": { "value": role },
                "name": { "value": inner_text.chars().take(120).collect::<String>() },
            }));
            next_id += 1;
            search_from = tag_close;
        }
    }

    if let Some(t) = extract_html_title(html) {
        nodes.push(serde_json::json!({
            "backendDOMNodeId": next_id,
            "frameId": frame_id,
            "role": { "value": "RootWebArea" },
            "name": { "value": t },
        }));
    }

    serde_json::to_vec(&serde_json::json!({ "nodes": nodes })).unwrap_or_else(|_| b"{}".to_vec())
}

fn strip_tags(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_tag = false;
    for ch in s.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn extract_attr(attrs: &str, name: &str) -> Option<String> {
    let lower = attrs.to_ascii_lowercase();
    let needle = format!("{name}=");
    let idx = lower.find(&needle)? + needle.len();
    let rest = &attrs[idx..];
    if let Some(q) = rest.chars().next()
        && (q == '"' || q == '\'')
    {
        let inner = &rest[q.len_utf8()..];
        let end = inner.find(q)?;
        return Some(inner[..end].to_string());
    }
    None
}

/// Fetches an HTTP URL either directly to loopback test servers (or via the configured
/// in-guest HTTP proxy bridge when running isolated inside `--network=none`).
pub async fn fetch_html_via_http(url: &str, proxy_addr: &str) -> Result<String, String> {
    let (scheme, rest) = url
        .split_once("://")
        .ok_or_else(|| format!("unsupported URL {url}"))?;
    if scheme != "http" && scheme != "https" {
        return Err(format!("unsupported scheme `{scheme}`"));
    }
    let (authority, path) = match rest.find('/') {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => (rest, "/"),
    };
    let (host, port) = if let Some((h, p)) = authority.rsplit_once(':')
        && !h.contains(':')
    {
        (h, p.parse::<u16>().map_err(|e| e.to_string())?)
    } else {
        (authority, if scheme == "https" { 443 } else { 80 })
    };

    // Route through guest proxy bridge when listener is bound, else direct loopback for local tests.
    let mut stream = if !proxy_addr.is_empty()
        && let Ok(proxy_stream) = TcpStream::connect(proxy_addr).await
    {
        proxy_stream
    } else {
        TcpStream::connect((host, port))
            .await
            .map_err(|e| format!("connect {host}:{port}: {e}"))?
    };

    let req = format!(
        "GET {url} HTTP/1.1\r\nHost: {authority}\r\nConnection: close\r\nUser-Agent: OrcinusGuest/0.13\r\n\r\n"
    );
    let _ = path;
    stream
        .write_all(req.as_bytes())
        .await
        .map_err(|e| e.to_string())?;

    let mut raw = Vec::new();
    stream
        .take(2 * 1024 * 1024)
        .read_to_end(&mut raw)
        .await
        .map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&raw);
    if let Some((_, body)) = text.split_once("\r\n\r\n") {
        return Ok(body.to_string());
    }
    Ok(text.into_owned())
}
