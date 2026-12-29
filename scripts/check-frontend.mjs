import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";

const ROOT = path.resolve(import.meta.dirname, "..");
const UI_DIR = path.join(ROOT, "ui");

function collectJsFiles(dir) {
  const out = [];
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) {
      // Bundled libraries are not ours to check.
      if (entry.name === "vendor") continue;
      out.push(...collectJsFiles(full));
    } else if (entry.isFile() && entry.name.endsWith(".js")) {
      out.push(full);
    }
  }
  return out.sort();
}

function checkJsSyntax(jsFiles) {
  for (const file of jsFiles) {
    execFileSync(process.execPath, ["--check", file], { stdio: "pipe" });
  }
  console.log(`[OK] JS syntax valid across ${jsFiles.length} files.`);
}

function checkHtmlHygiene(html) {
  const inlineStyles = [...html.matchAll(/\sstyle\s*=/gi)];
  if (inlineStyles.length > 0) {
    throw new Error(`Found ${inlineStyles.length} inline style="..." attributes in ui/index.html.`);
  }
  const inlineScripts = [...html.matchAll(/<script\b(?![^>]*\bsrc\s*=)[^>]*>/gi)];
  if (inlineScripts.length > 0) {
    throw new Error(`Found ${inlineScripts.length} inline <script> block(s) in ui/index.html.`);
  }
  console.log("[OK] ui/index.html has 0 inline styles and 0 inline <script> blocks.");
}

function checkI18n(html, jsFiles) {
  const i18nPath = path.join(UI_DIR, "i18n.js");
  const i18nSrc = fs.readFileSync(i18nPath, "utf8");
  const ctx = {
    localStorage: { getItem: () => null, setItem: () => {} },
    navigator: { language: "en" },
    document: {
      documentElement: { setAttribute: () => {} },
      querySelectorAll: () => [],
      title: "",
    },
  };
  new Function("window", "document", "navigator", "localStorage", i18nSrc)(
    ctx,
    ctx.document,
    ctx.navigator,
    ctx.localStorage,
  );

  const viDict = ctx.RustPixI18n?.TRANSLATIONS?.vi;
  const enDict = ctx.RustPixI18n?.TRANSLATIONS?.en;
  if (!viDict || !enDict) {
    throw new Error("Could not load TRANSLATIONS.vi / TRANSLATIONS.en from ui/i18n.js");
  }

  const viKeys = Object.keys(viDict);
  const enKeys = Object.keys(enDict);
  const missingInEn = viKeys.filter((k) => !Object.hasOwn(enDict, k));
  const missingInVi = enKeys.filter((k) => !Object.hasOwn(viDict, k));
  if (missingInEn.length > 0 || missingInVi.length > 0) {
    throw new Error(
      `i18n parity mismatch: missingInEn=[${missingInEn.join(", ")}], missingInVi=[${missingInVi.join(", ")}]`,
    );
  }

  const usedKeys = new Set(["app.docTitle"]);
  for (const m of html.matchAll(/data-i18n(?:-[a-z]+)?="([^"]+)"/g)) {
    usedKeys.add(m[1]);
  }
  for (const file of jsFiles) {
    const src = fs.readFileSync(file, "utf8");
    for (const m of src.matchAll(/\bt\(\s*["']([^"']+)["']/g)) {
      usedKeys.add(m[1]);
    }
    for (const m of src.matchAll(/\bhasKey\(\s*["']([^"']+)["']/g)) {
      usedKeys.add(m[1]);
    }
  }

  const missingFromDict = [...usedKeys].filter(
    (k) => !Object.hasOwn(viDict, k) || !Object.hasOwn(enDict, k),
  );
  if (missingFromDict.length > 0) {
    throw new Error(`Missing i18n keys in dictionary: ${missingFromDict.join(", ")}`);
  }

  // "<key>.mac" is looked up automatically by t("<key>") on macOS.
  const unusedKeys = viKeys.filter(
    (k) => !usedKeys.has(k.replace(/\.mac$/, "")) && !k.startsWith("nav.") && !k.startsWith("pre.builtin."),
  );
  if (unusedKeys.length > 0) {
    throw new Error(`Unused i18n keys found: ${unusedKeys.join(", ")}`);
  }

  console.log(`[OK] i18n parity verified (${viKeys.length}/${enKeys.length} keys, 0 missing, 0 unused).`);
}

function parseBlockVars(css, selectorRegex) {
  const m = css.match(selectorRegex);
  if (!m) throw new Error(`Could not find CSS block matching ${selectorRegex}`);
  const vars = {};
  for (const prop of m[1].matchAll(/(--[a-z0-9-]+)\s*:\s*([^;]+);/gi)) {
    vars[prop[1]] = prop[2].trim();
  }
  return vars;
}

function luminance(hex) {
  const clean = hex.trim().replace(/^#/, "");
  if (!/^[0-9a-fA-F]{6}$/.test(clean)) {
    throw new Error(`Expected 6-digit hex color, got: ${hex}`);
  }
  const [r, g, b] = clean
    .match(/.{2}/g)
    .map((h) => parseInt(h, 16) / 255)
    .map((v) => (v <= 0.03928 ? v / 12.92 : Math.pow((v + 0.055) / 1.055, 2.4)));
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

function contrastRatio(fgHex, bgHex) {
  const l1 = luminance(fgHex);
  const l2 = luminance(bgHex);
  const lighter = Math.max(l1, l2);
  const darker = Math.min(l1, l2);
  return (lighter + 0.05) / (darker + 0.05);
}

function checkContrast(css) {
  const light = parseBlockVars(css, /:root,\s*:root\[data-theme="light"\]\s*\{([\s\S]*?)\n\}/);
  const dark = parseBlockVars(css, /:root\[data-theme="dark"\]\s*\{([\s\S]*?)\n\}/);

  const checks = [
    ["light primary btn", light["--btn-primary-fg"] || light["--accent-contrast"], light["--btn-primary-bg"] || light["--accent"], 4.5],
    ["dark primary btn", dark["--btn-primary-fg"] || dark["--accent-contrast"], dark["--btn-primary-bg"] || dark["--accent"], 4.5],
    ["light warning solid btn", light["--btn-warning-fg"] || "#0f172a", light["--warning"], 4.5],
    ["dark warning solid btn", dark["--btn-warning-fg"] || "#0f172a", dark["--warning"], 4.5],
    ["light danger btn", light["--btn-danger-fg"] || "#ffffff", light["--btn-danger-bg"] || light["--danger"], 4.5],
    ["dark danger btn", dark["--btn-danger-fg"] || "#ffffff", dark["--btn-danger-bg"] || dark["--danger"], 4.5],
    ["light text-primary on surface", light["--text-primary"], light["--bg-surface"], 4.5],
    ["dark text-primary on surface", dark["--text-primary"], dark["--bg-surface"], 4.5],
    ["light text-muted on surface", light["--text-muted"], light["--bg-surface"], 4.5],
    ["dark text-muted on surface", dark["--text-muted"], dark["--bg-surface"], 4.5],
  ];

  for (const [label, fg, bg, minRatio] of checks) {
    const ratio = contrastRatio(fg, bg);
    if (ratio < minRatio) {
      throw new Error(`WCAG AA contrast failed for "${label}": ${ratio.toFixed(2)}:1 (${fg} on ${bg}) < ${minRatio}:1`);
    }
  }
  console.log(`[OK] All ${checks.length} WCAG 2.1 AA contrast checks passed (>= 4.5:1).`);
}

const html = fs.readFileSync(path.join(UI_DIR, "index.html"), "utf8");
const css = fs.readFileSync(path.join(UI_DIR, "styles.css"), "utf8");
const jsFiles = collectJsFiles(UI_DIR);

checkJsSyntax(jsFiles);
checkHtmlHygiene(html);
checkI18n(html, jsFiles);
checkContrast(css);
