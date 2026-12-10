#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DockerRuntimeKind {
    DockerDesktop,
    OrbStack,
    Colima,
    Podman,
    NativeDocker,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DockerRuntimeHint {
    pub socket_path: Option<String>,
    pub context_name: Option<String>,
    pub server_operating_system: Option<String>,
}

/// Passive detection of preinstalled Docker-compatible runtimes (Docker Desktop, OrbStack, Colima).
/// Strictly read-only inspection; never installs, starts, or manages those runtimes.
#[must_use]
pub fn detect_docker(hint: &DockerRuntimeHint) -> Option<DockerRuntimeKind> {
    let sock = hint
        .socket_path
        .as_deref()
        .unwrap_or("")
        .to_ascii_lowercase();
    let ctx = hint
        .context_name
        .as_deref()
        .unwrap_or("")
        .to_ascii_lowercase();
    let os = hint
        .server_operating_system
        .as_deref()
        .unwrap_or("")
        .to_ascii_lowercase();

    if sock.contains("orbstack") || ctx.contains("orbstack") || os.contains("orbstack") {
        return Some(DockerRuntimeKind::OrbStack);
    }
    if sock.contains("colima") || ctx.contains("colima") {
        return Some(DockerRuntimeKind::Colima);
    }
    if sock.contains("podman") || ctx.contains("podman") || os.contains("podman") {
        return Some(DockerRuntimeKind::Podman);
    }
    if os.contains("docker desktop") || ctx.contains("desktop") || sock.contains(".docker/run") {
        return Some(DockerRuntimeKind::DockerDesktop);
    }
    if !sock.is_empty() || !ctx.is_empty() {
        return Some(DockerRuntimeKind::NativeDocker);
    }
    None
}
