import fs from "node:fs";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import openapiTS, { astToString, COMMENT_HEADER } from "openapi-typescript";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const webRoot = path.resolve(__dirname, "..");
const repoRoot = path.resolve(webRoot, "../..");

const openApiPath = path.join(webRoot, "openapi", "orcinus-api.openapi.json");
const generatedPath = path.join(webRoot, "src", "api", "generated", "schema.ts");
const rustApiPath = path.join(repoRoot, "crates", "orcinus-agent", "src", "api.rs");

function fail(message) {
  console.error(`ERROR: ${message}`);
  process.exitCode = 1;
}

function parseRustRouterRoutes(rustSource) {
  const fnMarker = "fn build_api_router_with_gov";
  const start = rustSource.indexOf(fnMarker);
  if (start === -1) {
    throw new Error(`Could not find '${fnMarker}' in ${rustApiPath}`);
  }
  const body = rustSource.slice(start);
  const end = body.indexOf(".layer(");
  const routerBlock = end === -1 ? body : body.slice(0, end);

  const routeRegex = /\.route\(\s*"([^"]+)"\s*,\s*([^)]+)\)/gs;
  const routes = new Map();

  for (const match of routerBlock.matchAll(routeRegex)) {
    const routePath = match[1];
    const handlerExpr = match[2];
    const methods = [];
    for (const method of ["get", "post", "put", "patch", "delete"]) {
      const methodPattern = new RegExp(`\\b${method}\\(`);
      if (methodPattern.test(handlerExpr)) {
        methods.push(method);
      }
    }
    if (methods.length === 0) {
      throw new Error(`No HTTP methods detected for Rust route ${routePath}: ${handlerExpr}`);
    }
    routes.set(routePath, methods);
  }

  return routes;
}

async function main() {
  if (!fs.existsSync(openApiPath)) {
    fail(`Missing OpenAPI spec at ${openApiPath}`);
    return;
  }
  if (!fs.existsSync(generatedPath)) {
    fail(`Missing generated schema at ${generatedPath}. Run 'pnpm run codegen:api'.`);
    return;
  }

  const rawSpec = fs.readFileSync(openApiPath, "utf8");
  const spec = JSON.parse(rawSpec);

  if (spec.openapi !== "3.1.0") {
    fail(`Expected OpenAPI 3.1.0, got '${String(spec.openapi)}'`);
  }

  // 1. Check FR-001: SecretMetadataRecord must never expose value or value_enc
  const secretSchema = spec?.components?.schemas?.SecretMetadataRecord;
  if (!secretSchema || typeof secretSchema !== "object") {
    fail("Missing components.schemas.SecretMetadataRecord in OpenAPI spec");
  } else {
    const props = secretSchema.properties ?? {};
    for (const forbidden of ["value", "value_enc", "plaintext"]) {
      if (Object.prototype.hasOwnProperty.call(props, forbidden)) {
        fail(`SecretMetadataRecord must NOT expose forbidden property '${forbidden}' (FR-001)`);
      }
    }
    if (secretSchema.additionalProperties !== false) {
      fail("SecretMetadataRecord must set additionalProperties: false");
    }
  }

  // 2. Check generated TypeScript schema matches OpenAPI spec byte-for-byte
  const ast = await openapiTS(pathToFileURL(openApiPath));
  const expectedGenerated = `${COMMENT_HEADER}${astToString(ast)}`;
  const actualGenerated = fs.readFileSync(generatedPath, "utf8");

  if (actualGenerated !== expectedGenerated) {
    fail(
      "Generated schema drift detected between openapi/orcinus-api.openapi.json and src/api/generated/schema.ts. Run 'pnpm run codegen:api'.",
    );
  }

  // 3. Check Rust backend routes in crates/orcinus-agent/src/api.rs are all covered
  if (!fs.existsSync(rustApiPath)) {
    fail(`Missing Rust API source at ${rustApiPath}`);
    return;
  }
  const rustSource = fs.readFileSync(rustApiPath, "utf8");
  const rustRoutes = parseRustRouterRoutes(rustSource);

  if (rustRoutes.size === 0) {
    fail(`Parsed 0 routes from ${rustApiPath}`);
    return;
  }

  const specPaths = spec.paths ?? {};
  for (const [routePath, methods] of rustRoutes.entries()) {
    const pathItem = specPaths[routePath];
    if (!pathItem) {
      fail(
        `Backend route '${routePath}' from api.rs is missing in openapi/orcinus-api.openapi.json`,
      );
      continue;
    }
    for (const method of methods) {
      if (!pathItem[method]) {
        fail(
          `Backend route '${method.toUpperCase()} ${routePath}' from api.rs is missing in openapi/orcinus-api.openapi.json`,
        );
      }
    }
  }

  if (process.exitCode && process.exitCode !== 0) {
    return;
  }

  console.log(
    `OpenAPI contract drift check passed: ${rustRoutes.size} backend routes verified, ${Object.keys(specPaths).length} total OpenAPI paths, schema up-to-date.`,
  );
}

main().catch((err) => {
  console.error(err);
  process.exit(1);
});
