# macOS Guest Image Licensing & Hardware Gate (011 US2 / R3)

- **Apple Silicon only**: runs exclusively via Apple `Virtualization.framework` on Apple-branded arm64 hardware (`requires_hardware = 'apple_silicon'`).
- **EULA limit**: Apple macOS Software License Agreement limits concurrent virtualized instances to **at most 2** per Apple hardware host (`APPLE_EULA_MAX_VMS = 2`).
- **Non-Apple hardware**: `sandboxd-macos` and `MacosGuestDriver` fail closed on Linux, Windows, and Intel non-Apple hosts.
- Images are SHA-256 hashed and Ed25519-signed in the guest catalog; Uggla never redistributes macOS IPSW restore images (fetched directly from Apple CDN on Apple hardware).
