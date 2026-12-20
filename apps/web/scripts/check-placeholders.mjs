// Fails the build if placeholder text reaches any prerendered page.
// Runs after `next build` over the HTML and RSC payloads Next wrote.
import { readdirSync, readFileSync, statSync } from "node:fs";
import { join } from "node:path";

const root = join(import.meta.dirname, "..", ".next", "server", "app");
const needles = ["[PLACEHOLDER", "Photo to come", "logo\u003c/span"];
const found = [];

function walk(dir) {
  for (const name of readdirSync(dir)) {
    const path = join(dir, name);
    if (statSync(path).isDirectory()) walk(path);
    else if (/\.(html|rsc|body)$/.test(name)) {
      const text = readFileSync(path, "utf8");
      for (const n of needles) if (text.includes(n)) found.push(`${path}: ${n}`);
    }
  }
}

walk(root);
if (found.length > 0) {
  console.error("Placeholder text in rendered pages:\n" + found.join("\n"));
  process.exit(1);
}
console.log("No placeholder text in rendered pages.");
