// Checks that every UI text exists in every locale of the inlang project.
//
// For each locale file in `messages/` it reports keys that are missing or
// extra compared with the base locale, empty texts, and texts whose
// `{placeholders}` differ from the base locale. Exits with code 1 on any
// problem. Runs as part of `pnpm check` (and so `just check`).

import fs from "node:fs";
import path from "node:path";

// The project root; a different one can be given as the first argument.
const root = path.resolve(process.argv[2] ?? path.join(import.meta.dirname, ".."));
const settings = JSON.parse(
  fs.readFileSync(path.join(root, "project.inlang", "settings.json"), "utf8"),
);
const pattern = settings["plugin.inlang.messageFormat"].pathPattern;

/** @param {string} locale */
function load(locale) {
  const file = path.join(root, pattern.replace("{locale}", locale));
  const json = JSON.parse(fs.readFileSync(file, "utf8"));
  delete json.$schema;
  return { file: path.relative(root, file), json };
}

/** @param {string} text */
function placeholders(text) {
  return [...text.matchAll(/\{([^}]+)\}/g)].map((m) => m[1]).sort().join(",");
}

const base = load(settings.baseLocale);
const problems = [];

for (const locale of settings.locales) {
  const { file, json } = load(locale);
  for (const key of Object.keys(base.json)) {
    if (!(key in json)) problems.push(`${file}: missing "${key}"`);
  }
  for (const [key, text] of Object.entries(json)) {
    if (!(key in base.json)) {
      problems.push(`${file}: "${key}" is not in ${base.file}`);
      continue;
    }
    if (typeof text !== "string" || text.trim() === "") {
      problems.push(`${file}: "${key}" is empty or not a plain text`);
      continue;
    }
    if (placeholders(text) !== placeholders(base.json[key])) {
      problems.push(`${file}: "${key}" has other {placeholders} than ${base.file}`);
    }
  }
}

if (problems.length > 0) {
  console.error(`Translation check failed:\n  ${problems.join("\n  ")}`);
  process.exit(1);
}
console.log(
  `Translation check passed: ${Object.keys(base.json).length} texts in ${settings.locales.join(", ")}.`,
);
