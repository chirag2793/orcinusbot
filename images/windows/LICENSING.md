# Windows Guest Image Licensing & Provisioning (011 US2 / R2)

- Uggla **never** redistributes Windows OS media, ISOs, or product keys.
- Operators or desktop users supply their own licensed Windows 11/Server ISO and product key (recorded in `guest_images.license_note`).
- Hyper-V / QEMU images carry only the signed Uggla guest agent (`sandboxd-windows`) and provisioning metadata.
- Guest images are SHA-256 hashed and Ed25519-signed in the guest catalog before admission.
