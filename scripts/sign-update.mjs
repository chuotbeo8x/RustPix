// Creates and checks the signature that lets the app update itself. Needs only Node.js.
//
//   node scripts/sign-update.mjs new-key <file>   Create a key pair. The private key goes to <file>.
//   node scripts/sign-update.mjs check            Check that UPDATE_SIGNING_KEY fits the app.
//   node scripts/sign-update.mjs sign <version>   Write dist/update.json and dist/update.json.sig.
import crypto from "node:crypto";
import fs from "node:fs";
import path from "node:path";

const ROOT = path.resolve(import.meta.dirname, "..");
const PUBLIC_KEY_FILE = path.join(ROOT, "src-tauri", "update-key.pub");
const DIST = path.join(ROOT, "dist");
/** Keys must match PLATFORM in src-tauri/src/update.rs. */
const DOWNLOADS = {
  "windows-x64": "RustPix-Portable-win-x64.zip",
  "macos-universal": "RustPix-macOS-universal.dmg",
};

function fail(message) {
  console.error(`[ERROR] ${message}`);
  process.exit(1);
}

function publicPem(key) {
  return crypto.createPublicKey(key).export({ type: "spki", format: "pem" });
}

function newKey(file) {
  if (!file) fail("Usage: node scripts/sign-update.mjs new-key <file>");
  const target = path.resolve(file);
  if (!path.relative(ROOT, target).startsWith("..") && !path.isAbsolute(path.relative(ROOT, target))) {
    fail("Keep the private key outside this repository.");
  }
  if (fs.existsSync(PUBLIC_KEY_FILE) && fs.readFileSync(PUBLIC_KEY_FILE, "utf8").trim()) {
    fail("The app already has a key. Installed copies stop updating if it changes.");
  }
  const { privateKey } = crypto.generateKeyPairSync("ed25519");
  // "wx" refuses to overwrite an existing key.
  fs.writeFileSync(target, privateKey.export({ type: "pkcs8", format: "pem" }), {
    flag: "wx",
    mode: 0o600,
  });
  fs.writeFileSync(PUBLIC_KEY_FILE, publicPem(privateKey));
  console.log(`[OK] Private key: ${target}`);
  console.log("     Save it as the GitHub secret UPDATE_SIGNING_KEY and keep a backup. Never share it.");
  console.log("[OK] Public key: src-tauri/update-key.pub (safe to commit)");
}

/** Reads the private key made by `ssh-keygen -t ed25519`, a format that Node.js cannot open. */
function readOpenSshKey(text) {
  const data = Buffer.from(text.replace(/-----[^-]+-----|\s/g, ""), "base64");
  const magic = "openssh-key-v1\0";
  if (data.toString("latin1", 0, magic.length) !== magic) throw new Error("not an OpenSSH key");
  const reader = (buffer, offset = 0) => () => {
    const start = offset + 4;
    offset = start + buffer.readUInt32BE(offset);
    return buffer.subarray(start, offset);
  };
  const next = reader(data, magic.length);
  if (next().toString() !== "none") {
    fail("UPDATE_SIGNING_KEY is locked with a password. Use a key without one.");
  }
  next(); // Password settings, empty here.
  next();
  // The rest: number of keys, public key, private part. The count is always 1.
  const body = data.subarray(magic.length + 4 + "none".length + 4 + "none".length + 4 + 4);
  const nextPart = reader(body);
  nextPart();
  const nextField = reader(nextPart(), 8); // Skips two check numbers.
  if (nextField().toString() !== "ssh-ed25519") fail("UPDATE_SIGNING_KEY must be an Ed25519 key.");
  const x = nextField();
  const d = nextField().subarray(0, 32);
  const jwk = { kty: "OKP", crv: "Ed25519", x: x.toString("base64url"), d: d.toString("base64url") };
  return crypto.createPrivateKey({ key: jwk, format: "jwk" });
}

function loadKey() {
  const pem = process.env.UPDATE_SIGNING_KEY;
  if (!pem?.trim()) fail("The GitHub secret UPDATE_SIGNING_KEY is missing, so this release cannot be signed.");
  let key;
  try {
    key = pem.includes("OPENSSH PRIVATE KEY") ? readOpenSshKey(pem) : crypto.createPrivateKey(pem.trim());
  } catch {
    fail("UPDATE_SIGNING_KEY is not a private key. Paste the whole file, including the BEGIN and END lines.");
  }
  const expected = fs.readFileSync(PUBLIC_KEY_FILE, "utf8");
  if (publicPem(key).replace(/\s/g, "") !== expected.replace(/\s/g, "")) {
    fail("UPDATE_SIGNING_KEY does not fit src-tauri/update-key.pub.");
  }
  return key;
}

function sign(version) {
  if (!/^\d+\.\d+\.\d+/.test(version || "")) fail("Usage: node scripts/sign-update.mjs sign <version>");
  const cargo = fs.readFileSync(path.join(ROOT, "src-tauri", "Cargo.toml"), "utf8");
  const appVersion = cargo.match(/^version = "([^"]+)"/m)?.[1];
  if (appVersion !== version) fail(`The tag says ${version} but the app is ${appVersion}.`);

  const key = loadKey();
  const files = {};
  for (const [platform, name] of Object.entries(DOWNLOADS)) {
    const bytes = fs.readFileSync(path.join(DIST, name));
    files[platform] = {
      name,
      size: bytes.length,
      sha256: crypto.createHash("sha256").update(bytes).digest("hex"),
    };
  }
  const json = Buffer.from(`${JSON.stringify({ version, files }, null, 2)}\n`);
  const signature = crypto.sign(null, json, key);
  if (!crypto.verify(null, json, crypto.createPublicKey(key), signature)) fail("The signature check failed.");
  fs.writeFileSync(path.join(DIST, "update.json"), json);
  fs.writeFileSync(path.join(DIST, "update.json.sig"), `${signature.toString("base64")}\n`);
  console.log(`[OK] Signed update.json for version ${version}.`);
}

const [command, argument] = process.argv.slice(2);
if (command === "new-key") newKey(argument);
else if (command === "check") {
  loadKey();
  console.log("[OK] UPDATE_SIGNING_KEY fits the app.");
} else if (command === "sign") sign(argument);
else fail("Use new-key, check or sign.");
