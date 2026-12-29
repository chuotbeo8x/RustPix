// Writes the license text of every library that ends up in the release binary.
// Usage: node scripts/generate-notices.mjs <output file> [target triple]
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";

const ROOT = path.resolve(import.meta.dirname, "..");
const [output, target = "x86_64-pc-windows-msvc"] = process.argv.slice(2);
if (!output) {
  console.error("Usage: node scripts/generate-notices.mjs <output file> [target triple]");
  process.exit(1);
}

const LICENSE_FILE = /^(licen[sc]e|copying|notice|copyright|patents|unlicense)([-_. ].*)?$/i;
const SOURCE_FILE = /\.(rs|c|h|cpp|py|js|html|toml|json)$/i;
const SKIPPED_DIRS = new Set([".git", "target", "node_modules", "tests", "examples", "benches"]);

function licenseFiles(dir) {
  const out = [];
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) {
      if (!SKIPPED_DIRS.has(entry.name)) out.push(...licenseFiles(full));
    } else if (entry.isFile() && LICENSE_FILE.test(entry.name) && !SOURCE_FILE.test(entry.name)) {
      out.push(full);
    }
  }
  return out.sort();
}

const metadata = JSON.parse(
  execFileSync(
    "cargo",
    [
      "metadata",
      "--locked",
      "--format-version=1",
      `--filter-platform=${target}`,
      `--manifest-path=${path.join(ROOT, "src-tauri", "Cargo.toml")}`,
    ],
    { encoding: "utf8", maxBuffer: 256 * 1024 * 1024, stdio: ["ignore", "pipe", "inherit"] },
  ),
);

// Follow normal dependencies only: build and test tools are not part of the binary.
const nodes = new Map(metadata.resolve.nodes.map((node) => [node.id, node]));
const shipped = new Set();
const queue = [metadata.resolve.root];
while (queue.length > 0) {
  const id = queue.pop();
  if (shipped.has(id)) continue;
  shipped.add(id);
  for (const dep of nodes.get(id).deps) {
    if (dep.dep_kinds.some((kind) => kind.kind === null)) queue.push(dep.pkg);
  }
}

const crates = metadata.packages
  .filter((pkg) => shipped.has(pkg.id) && pkg.id !== metadata.resolve.root)
  .sort((a, b) => a.name.localeCompare(b.name, "en") || a.version.localeCompare(b.version, "en"));

// Many crates carry the same text, so print each text once with the crates that use it.
const texts = new Map();
const withoutFile = [];
for (const pkg of crates) {
  const label = `${pkg.name} ${pkg.version}`;
  const dir = path.dirname(pkg.manifest_path);
  const files = licenseFiles(dir);
  if (files.length === 0) withoutFile.push(pkg);
  for (const file of files) {
    const text = fs.readFileSync(file, "utf8").replace(/\r\n/g, "\n").trim();
    if (!text) continue;
    if (!texts.has(text)) texts.set(text, new Set());
    texts.get(text).add(label);
  }
}

// The one library that is not a crate: it lives in the interface files.
const OPENCV = "OpenCV 4.12.0 (ui/vendor/opencv.js)";
const opencvText = fs.readFileSync(path.join(ROOT, "ui", "vendor", "opencv-LICENSE.txt"), "utf8");
texts.set(opencvText.replace(/\r\n/g, "\n").trim(), new Set([OPENCV]));

const RULE = "=".repeat(78);
const lines = [
  "RustPix - third-party notices",
  "",
  `RustPix includes the ${crates.length + 1} libraries below. Their license texts follow the list.`,
  "The source of each library is at https://crates.io/crates/<name>/<version>.",
  "OpenCV comes from https://github.com/opencv/opencv.",
  "",
  `- ${OPENCV}: Apache-2.0`,
  ...crates.map((pkg) => `- ${pkg.name} ${pkg.version}: ${pkg.license ?? "see text below"}`),
  "",
];
if (withoutFile.length > 0) {
  lines.push(
    RULE,
    "These libraries publish no separate license file. The license they declare applies:",
    "",
  );
  for (const pkg of withoutFile) {
    const authors = pkg.authors.length > 0 ? `, by ${pkg.authors.join(", ")}` : "";
    lines.push(`- ${pkg.name} ${pkg.version}: ${pkg.license}${authors} (${pkg.repository ?? "crates.io"})`);
  }
  lines.push("");
}
for (const [text, users] of texts) {
  lines.push(RULE, `Used by: ${[...users].join(", ")}`, RULE, "", text, "");
}

fs.mkdirSync(path.dirname(path.resolve(output)), { recursive: true });
fs.writeFileSync(output, `${lines.join("\n")}\n`);
console.log(`[OK] ${output}: ${crates.length + 1} libraries, ${texts.size} license texts.`);
