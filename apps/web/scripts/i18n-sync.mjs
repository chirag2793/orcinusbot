// Keeps src/i18n/en.json in step with the messages written in the code.
//
// Every <FormattedMessage id defaultMessage> and intl.formatMessage({ id, defaultMessage }) /
// defineMessages entry carries its English text in the code. A translator needs all of them in
// one catalog, so this adds the ones en.json lacks. It never changes a message that is already
// there, and never removes one.
//
//   pnpm i18n:sync    add the missing messages to en.json
//   pnpm i18n:check   fail if any are missing (CI)
//
// A new language is a new file, src/i18n/<tag>.json, with the same keys and the same {placeholders}
// as en.json; src/i18n/i18n.test.ts checks both.
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import ts from "typescript";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const srcDir = path.join(root, "src");
const catalogPath = path.join(srcDir, "i18n", "en.json");

function sourceFiles(dir) {
  const out = [];
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) {
      if (entry.name !== "generated" && entry.name !== "node_modules") {
        out.push(...sourceFiles(full));
      }
    } else if (/\.(ts|tsx)$/.test(entry.name) && !/\.(test|stories)\./.test(entry.name)) {
      out.push(full);
    }
  }
  return out;
}

function text(node) {
  if (!node) {
    return undefined;
  }
  if (ts.isStringLiteral(node) || ts.isNoSubstitutionTemplateLiteral(node)) {
    return node.text;
  }
  if (ts.isJsxExpression(node)) {
    return text(node.expression);
  }
  return undefined;
}

function messagesIn(file) {
  const found = [];
  const source = ts.createSourceFile(
    file,
    fs.readFileSync(file, "utf8"),
    ts.ScriptTarget.Latest,
    true,
    file.endsWith("x") ? ts.ScriptKind.TSX : ts.ScriptKind.TS,
  );
  const visit = (node) => {
    // <FormattedMessage id="a" defaultMessage="b" />
    if (ts.isJsxSelfClosingElement(node) || ts.isJsxOpeningElement(node)) {
      const attrs = new Map(
        node.attributes.properties
          .filter(ts.isJsxAttribute)
          .map((a) => [a.name.getText(), a.initializer]),
      );
      const id = text(attrs.get("id"));
      const def = text(attrs.get("defaultMessage"));
      if (id !== undefined && def !== undefined) {
        found.push([id, def]);
      }
    }
    // { id: "a", defaultMessage: "b" }
    if (ts.isObjectLiteralExpression(node)) {
      const props = new Map(
        node.properties
          .filter(ts.isPropertyAssignment)
          .map((p) => [p.name.getText(), text(p.initializer)]),
      );
      if (props.get("id") !== undefined && props.get("defaultMessage") !== undefined) {
        found.push([props.get("id"), props.get("defaultMessage")]);
      }
    }
    ts.forEachChild(node, visit);
  };
  visit(source);
  return found;
}

const catalog = JSON.parse(fs.readFileSync(catalogPath, "utf8"));
const missing = new Map();
for (const file of sourceFiles(srcDir)) {
  for (const [id, def] of messagesIn(file)) {
    if (!(id in catalog) && !missing.has(id)) {
      missing.set(id, def);
    }
  }
}

if (process.argv.includes("--check")) {
  if (missing.size > 0) {
    console.error(
      `${missing.size} messages in the code are not in src/i18n/en.json (run pnpm i18n:sync):`,
    );
    for (const id of [...missing.keys()].slice(0, 20)) {
      console.error(`  ${id}`);
    }
    process.exitCode = 1;
  } else {
    console.log("en.json has every message in the code.");
  }
} else {
  for (const [id, def] of missing) {
    catalog[id] = def;
  }
  fs.writeFileSync(catalogPath, `${JSON.stringify(catalog, null, 2)}\n`);
  console.log(`Added ${missing.size} messages to src/i18n/en.json.`);
}
