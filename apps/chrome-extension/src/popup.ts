const statusEl = document.getElementById("status");
const codeInput = document.getElementById("pairing-code") as HTMLInputElement | null;
const pairBtn = document.getElementById("pair-btn");
const revokeBtn = document.getElementById("revoke-btn");

pairBtn?.addEventListener("click", () => {
  const code = codeInput?.value.trim() ?? "";
  if (!code) {
    if (statusEl) statusEl.textContent = "Enter the one-time pairing code from Uggla Desktop.";
    return;
  }
  chrome.runtime.sendMessage({ type: "pair_request", pairing_code: code });
});

revokeBtn?.addEventListener("click", () => {
  chrome.runtime.sendMessage({ type: "revoke_request", reason: "user_popup_revoke" });
  if (statusEl) statusEl.textContent = "Disconnected and revoked.";
});
