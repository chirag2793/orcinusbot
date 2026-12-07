// @ts-check
/** @type {import('@stryker-mutator/api/core').PartialStrykerOptions} */
const config = {
  packageManager: "pnpm",
  testRunner: "vitest",
  plugins: ["@stryker-mutator/vitest-runner"],
  vitest: {
    configFile: "vitest.config.ts",
  },
  mutate: [
    "src/api/eventReducer.ts",
    "src/components/SafeMarkdown.tsx",
    "src/security/csp.ts",
    "src/security/canary.ts",
  ],
  thresholds: {
    high: 80,
    low: 70,
    break: 70,
  },
  reporters: ["progress", "clear-text", "json"],
  jsonReporter: {
    fileName: "reports/mutation/mutation.json",
  },
  concurrency: 4,
  ignoreStatic: true,
};

export default config;
