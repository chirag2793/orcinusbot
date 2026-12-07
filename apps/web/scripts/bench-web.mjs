#!/usr/bin/env node
import fs from "node:fs";
import path from "node:path";
import { performance } from "node:perf_hooks";
import { fileURLToPath } from "node:url";
import zlib from "node:zlib";
import { JSDOM } from "jsdom";
import { createServer } from "vite";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const webRoot = path.resolve(__dirname, "..");
const repoRoot = path.resolve(webRoot, "../..");
const baselinesPath = path.join(repoRoot, "tests", "bench", "web_baselines.json");
const distDir = path.join(webRoot, "dist");

const EVENT_COUNT = 10_000;
const EVENT_ROUNDS = 5;
const MARKDOWN_COUNT = 1_000;
const MARKDOWN_ROUNDS = 3;

function setupDomGlobals() {
  const dom = new JSDOM("<!doctype html><html><body></body></html>", {
    url: "https://orcinus.local/",
  });
  Object.defineProperty(globalThis, "window", { value: dom.window, configurable: true });
  Object.defineProperty(globalThis, "document", { value: dom.window.document, configurable: true });
  Object.defineProperty(globalThis, "DOMParser", {
    value: dom.window.DOMParser,
    configurable: true,
  });
  Object.defineProperty(globalThis, "Node", { value: dom.window.Node, configurable: true });
  return dom;
}

function median(values) {
  const sorted = [...values].sort((a, b) => a - b);
  const mid = Math.floor(sorted.length / 2);
  if (sorted.length % 2 === 0) {
    return (sorted[mid - 1] + sorted[mid]) / 2;
  }
  return sorted[mid];
}

function buildEventFixtures(count) {
  const sessionId = "11111111-1111-1111-1111-111111111111";
  const runId = "aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa";
  const frames = new Array(count);
  for (let i = 0; i < count; i += 1) {
    const seq = i + 1;
    const mod = i % 10;
    if (mod === 8) {
      frames[i] = {
        event_seq: seq,
        session_id: sessionId,
        tool_call: {
          run_id: runId,
          call_id: `call-${String(i)}`,
          tool: "browser.navigate",
          args_redacted: '{"url":"https://example.test"}',
        },
      };
    } else if (mod === 9) {
      frames[i] = {
        event_seq: seq,
        session_id: sessionId,
        tool_result: {
          run_id: runId,
          call_id: `call-${String(i - 1)}`,
          tool: "browser.navigate",
          summary_redacted: "Loaded page",
          tainted: false,
        },
      };
    } else {
      frames[i] = {
        event_seq: seq,
        session_id: sessionId,
        delta: {
          run_id: runId,
          text: "token ",
        },
      };
    }
  }
  return frames;
}

function benchmarkEventReducer(createInitialAgentEventState, reduceAgentEvent) {
  const frames = buildEventFixtures(EVENT_COUNT);

  // Warmup
  let warm = createInitialAgentEventState();
  for (let i = 0; i < 1_000; i += 1) {
    warm = reduceAgentEvent(warm, frames[i]);
  }

  const samplesMs = [];
  for (let r = 0; r < EVENT_ROUNDS; r += 1) {
    let state = createInitialAgentEventState();
    const start = performance.now();
    for (let i = 0; i < EVENT_COUNT; i += 1) {
      state = reduceAgentEvent(state, frames[i]);
    }
    const elapsedMs = performance.now() - start;
    if (Object.keys(state.sessions).length !== 1) {
      throw new Error("Unexpected reducer state during benchmark");
    }
    samplesMs.push(elapsedMs);
  }

  const durationMs = median(samplesMs);
  const opsPerSec = (EVENT_COUNT / durationMs) * 1000;
  return {
    duration_ms: Number(durationMs.toFixed(3)),
    ops: EVENT_COUNT,
    ops_per_sec: Number(opsPerSec.toFixed(1)),
  };
}

function benchmarkSafeMarkdown(sanitizeMarkdownToHtml) {
  const sampleMarkdown = [
    "# Agent Run Summary",
    "",
    "Completed **analysis** with `0` policy violations.",
    "",
    "- Checked [documentation](https://example.com/docs)",
    "- Blocked <script>alert(1)</script> and [bad](javascript:alert(1))",
    "- Redacted key sk-proj1234567890abcdef and Bearer secret_token_123456",
    "",
    "| Check | Status |",
    "| --- | --- |",
    "| CSP | Pass |",
  ].join("\n");

  // Warmup and sanity check
  const sanity = sanitizeMarkdownToHtml(sampleMarkdown);
  if (sanity.includes("<script") || sanity.includes("javascript:") || sanity.includes("sk-proj")) {
    throw new Error("SafeMarkdown failed sanitization sanity check during benchmark");
  }
  for (let i = 0; i < 50; i += 1) {
    sanitizeMarkdownToHtml(sampleMarkdown);
  }

  const samplesMs = [];
  for (let r = 0; r < MARKDOWN_ROUNDS; r += 1) {
    const start = performance.now();
    let totalLen = 0;
    for (let i = 0; i < MARKDOWN_COUNT; i += 1) {
      totalLen += sanitizeMarkdownToHtml(sampleMarkdown).length;
    }
    const elapsedMs = performance.now() - start;
    if (totalLen === 0) {
      throw new Error("Unexpected empty SafeMarkdown output");
    }
    samplesMs.push(elapsedMs);
  }

  const durationMs = median(samplesMs);
  const opsPerSec = (MARKDOWN_COUNT / durationMs) * 1000;
  return {
    duration_ms: Number(durationMs.toFixed(3)),
    ops: MARKDOWN_COUNT,
    ops_per_sec: Number(opsPerSec.toFixed(1)),
  };
}

function collectBundleFiles(dir) {
  const entries = fs.readdirSync(dir, { withFileTypes: true });
  const files = [];
  for (const entry of entries) {
    const fullPath = path.join(dir, entry.name);
    if (entry.isDirectory()) {
      files.push(...collectBundleFiles(fullPath));
    } else if (entry.isFile() && /\.(js|css|html)$/i.test(entry.name)) {
      files.push(fullPath);
    }
  }
  return files;
}

function measureDistGzipBytes() {
  if (!fs.existsSync(distDir)) {
    throw new Error(
      `Missing build output at ${distDir}. Run 'pnpm run build' or 'vite build' first.`,
    );
  }
  const files = collectBundleFiles(distDir);
  if (files.length === 0) {
    throw new Error(`No .js/.css/.html bundle files found under ${distDir}`);
  }
  let totalGzipBytes = 0;
  for (const file of files) {
    const raw = fs.readFileSync(file);
    const gz = zlib.gzipSync(raw, { level: 9 });
    totalGzipBytes += gz.byteLength;
  }
  return {
    bytes: totalGzipBytes,
    file_count: files.length,
  };
}

async function main() {
  const updateBaselines = process.argv.includes("--update-baselines");
  const dom = setupDomGlobals();

  const vite = await createServer({
    root: webRoot,
    server: { middlewareMode: true },
    appType: "custom",
    logLevel: "silent",
    optimizeDeps: { noDiscovery: true },
  });

  let eventBench;
  let markdownBench;
  try {
    const reducerMod = await vite.ssrLoadModule("/src/api/eventReducer.ts");
    const markdownMod = await vite.ssrLoadModule("/src/components/SafeMarkdown.tsx");

    eventBench = benchmarkEventReducer(
      reducerMod.createInitialAgentEventState,
      reducerMod.reduceAgentEvent,
    );
    markdownBench = benchmarkSafeMarkdown(markdownMod.sanitizeMarkdownToHtml);
  } finally {
    await vite.close();
    dom.window.close();
  }

  const distBench = measureDistGzipBytes();

  const measured = {
    regression_threshold_pct: 20.0,
    benchmarks: {
      event_reducer_10k: {
        duration_ms: eventBench.duration_ms,
        ops: eventBench.ops,
        ops_per_sec: eventBench.ops_per_sec,
        unit: "ms",
      },
      safe_markdown_sanitize_1k: {
        duration_ms: markdownBench.duration_ms,
        ops: markdownBench.ops,
        ops_per_sec: markdownBench.ops_per_sec,
        unit: "ms",
      },
      dist_bundle_gzip: {
        bytes: distBench.bytes,
        file_count: distBench.file_count,
        unit: "bytes",
      },
    },
  };

  if (updateBaselines) {
    fs.mkdirSync(path.dirname(baselinesPath), { recursive: true });
    fs.writeFileSync(baselinesPath, `${JSON.stringify(measured, null, 2)}\n`, "utf8");
    console.log(`Recorded web baselines to ${baselinesPath}`);
    console.log(JSON.stringify(measured, null, 2));
    return;
  }

  if (!fs.existsSync(baselinesPath)) {
    throw new Error(`Missing ${baselinesPath}. Run with --update-baselines to record baselines.`);
  }

  const baselineFile = JSON.parse(fs.readFileSync(baselinesPath, "utf8"));
  const threshold = Number(baselineFile.regression_threshold_pct);
  const baselines = baselineFile.benchmarks;
  let failed = false;

  const checkMetric = (name, currentVal, baselineVal, unit, extra = "") => {
    const deltaPct = ((currentVal - baselineVal) / baselineVal) * 100.0;
    const sign = deltaPct >= 0 ? "+" : "";
    console.log(
      `${name}: current=${String(currentVal)}${unit} baseline=${String(baselineVal)}${unit} delta=${sign}${deltaPct.toFixed(1)}%${extra}`,
    );
    if (deltaPct > threshold) {
      console.error(
        `ERROR: ${name} regressed by ${sign}${deltaPct.toFixed(1)}% (limit +${threshold.toFixed(1)}%)`,
      );
      failed = true;
    }
  };

  checkMetric(
    "event_reducer_10k",
    eventBench.duration_ms,
    Number(baselines.event_reducer_10k.duration_ms),
    "ms",
    ` (${String(eventBench.ops_per_sec)} events/s)`,
  );
  checkMetric(
    "safe_markdown_sanitize_1k",
    markdownBench.duration_ms,
    Number(baselines.safe_markdown_sanitize_1k.duration_ms),
    "ms",
    ` (${String(markdownBench.ops_per_sec)} docs/s)`,
  );
  checkMetric(
    "dist_bundle_gzip",
    distBench.bytes,
    Number(baselines.dist_bundle_gzip.bytes),
    "B",
    ` (${String(distBench.file_count)} files)`,
  );

  if (failed) {
    process.exit(1);
  }
}

main().catch((err) => {
  console.error(err);
  process.exit(1);
});
