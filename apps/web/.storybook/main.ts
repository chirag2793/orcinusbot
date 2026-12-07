import { createRequire } from "node:module";
import path from "node:path";
import type { StorybookConfig } from "@storybook/react-vite";

const requireFromHere = createRequire(import.meta.url);
const reactViteDir = path.dirname(requireFromHere.resolve("@storybook/react-vite/package.json"));
const requireFromReactVite = createRequire(path.join(reactViteDir, "package.json"));
const reactRendererDir = path.dirname(
  requireFromReactVite.resolve("@storybook/react/package.json"),
);

const config: StorybookConfig = {
  stories: ["../src/**/*.stories.@(ts|tsx)"],
  addons: ["@storybook/addon-a11y"],
  framework: {
    name: "@storybook/react-vite",
    options: {},
  },
  viteFinal(viteConfig) {
    return {
      ...viteConfig,
      resolve: {
        ...viteConfig.resolve,
        alias: {
          ...viteConfig.resolve?.alias,
          "@storybook/react": reactRendererDir,
        },
      },
    };
  },
};

export default config;
