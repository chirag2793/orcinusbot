/**
 * On-demand content helper injected only via `activeTab` + `chrome.scripting`.
 * Never accesses `document.cookie` or profile storage.
 */

export interface TabSnapshotNode {
  role: string;
  name: string;
  tag: string;
}

export function collectAccessibleSummary(): TabSnapshotNode[] {
  const nodes: TabSnapshotNode[] = [];
  const candidates = document.querySelectorAll("a, button, input, select, textarea, h1, h2, h3");
  for (const el of candidates) {
    const tag = el.tagName.toLowerCase();
    const role = el.getAttribute("role") ?? tag;
    const name = (el.getAttribute("aria-label") ?? el.textContent ?? "").trim().slice(0, 120);
    if (name.length > 0) {
      nodes.push({ role, name, tag });
    }
  }
  return nodes;
}
