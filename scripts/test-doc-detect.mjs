// Checks the document finder on drawn scenes: node scripts/test-doc-detect.mjs
import { createRequire } from "node:module";

const require = createRequire(import.meta.url);
require("../ui/js/doc-geometry.js");
require("../ui/js/doc-detect.js");
const cv = await require("../ui/vendor/opencv.js");
const { DocGeometry: G, DocDetect } = globalThis;

const WIDTH = 1200;
const HEIGHT = 900;

/** Same numbers on every run, so a failure can be repeated. */
function noise(seed) {
  let state = seed;
  return () => {
    state = (state * 1103515245 + 12345) % 2147483648;
    return state / 2147483648 - 0.5;
  };
}

function scene(base, seed) {
  const data = new Uint8ClampedArray(WIDTH * HEIGHT * 4);
  const random = noise(seed);
  for (let y = 0; y < HEIGHT; y += 1) {
    for (let x = 0; x < WIDTH; x += 1) {
      const light = 1 - 0.15 * (x / WIDTH) + random() * 0.05;
      const i = (y * WIDTH + x) * 4;
      for (let c = 0; c < 3; c += 1) data[i + c] = base[c] * light;
      data[i + 3] = 255;
    }
  }
  return { data, width: WIDTH, height: HEIGHT };
}

/** Paints a flat sheet into the photo; `paint(u, v)` gives the color at a spot on the sheet. */
function drawSheet(image, corners, paint) {
  const [a, b, c, d] = corners;
  const dx1 = b.x - c.x;
  const dx2 = d.x - c.x;
  const dy1 = b.y - c.y;
  const dy2 = d.y - c.y;
  const sx = a.x - b.x + c.x - d.x;
  const sy = a.y - b.y + c.y - d.y;
  const det = dx1 * dy2 - dx2 * dy1;
  const g = (sx * dy2 - dx2 * sy) / det;
  const h = (dx1 * sy - sx * dy1) / det;
  const m = [b.x - a.x + g * b.x, d.x - a.x + h * d.x, a.x, b.y - a.y + g * b.y, d.y - a.y + h * d.y, a.y, g, h];
  // Photo to sheet: the inverse of the matrix above.
  const [m0, m1, m2, m3, m4, m5, m6, m7] = m;
  const inv = [
    m4 - m5 * m7, m2 * m7 - m1, m1 * m5 - m2 * m4,
    m5 * m6 - m3, m0 - m2 * m6, m2 * m3 - m0 * m5,
    m3 * m7 - m4 * m6, m1 * m6 - m0 * m7, m0 * m4 - m1 * m3,
  ];
  for (let y = 0; y < HEIGHT; y += 1) {
    for (let x = 0; x < WIDTH; x += 1) {
      const w = inv[6] * x + inv[7] * y + inv[8];
      const u = (inv[0] * x + inv[1] * y + inv[2]) / w;
      const v = (inv[3] * x + inv[4] * y + inv[5]) / w;
      if (u < 0 || u > 1 || v < 0 || v > 1) continue;
      image.data.set(paint(u, v), (y * WIDTH + x) * 4);
    }
  }
}

const card = (u, v) => {
  if (u > 0.06 && u < 0.3 && v > 0.3 && v < 0.85) return [96, 130, 180];
  const line = Math.floor(v * 14);
  const inLine = v * 14 - line > 0.3 && v * 14 - line < 0.75;
  if (u > 0.36 && u < 0.9 && line >= 2 && line <= 12 && line % 2 === 0 && inLine && Math.floor(u * 60) % 3 !== 0) {
    return [50, 50, 60];
  }
  return [232, 236, 222];
};
const phone = (u, v) => (u > 0.05 && u < 0.95 && v > 0.03 && v < 0.97 ? [28, 30, 38] : [12, 12, 14]);

const points = (...xy) => xy.map(([x, y]) => ({ x, y }));
const CARD = points([330, 260], [840, 210], [900, 560], [300, 600]);
const TILTED = points([420, 160], [860, 330], [700, 740], [230, 520]);
const LEFT = points([90, 240], [540, 220], [550, 520], [80, 510]);
const RIGHT = points([640, 380], [1110, 400], [1100, 700], [630, 690]);
const TABLE = [112, 84, 62];

let failed = 0;
function check(name, ok, detail) {
  if (!ok) failed += 1;
  console.log(`${ok ? "[OK]" : "[FAIL]"} ${name}${ok ? "" : `: ${detail}`}`);
}

/** Largest distance in pixels between found and drawn corners, whichever corner comes first. */
function cornerError(quad, wanted) {
  const found = G.toPixels(quad, WIDTH, HEIGHT);
  return Math.min(
    ...[0, 1, 2, 3].map((shift) => Math.max(...found.map((p, i) => G.distance(p, wanted[(i + shift) % 4])))),
  );
}

function expectOne(name, corners, base) {
  const image = scene(base, 7);
  drawSheet(image, corners, card);
  const found = DocDetect.detect(cv, image);
  const error = found.documents.length ? cornerError(found.documents[0].quad, corners) : Infinity;
  check(name, found.status === "sure" && error < 6, `${found.status}, off by ${error.toFixed(1)}px`);
}

expectOne("finds a card on a table", CARD, TABLE);
expectOne("finds a tilted card", TILTED, TABLE);
expectOne("finds a light card on a gray surface", CARD, [168, 168, 172]);

{
  const image = scene(TABLE, 3);
  drawSheet(image, LEFT, card);
  drawSheet(image, RIGHT, card);
  const found = DocDetect.detect(cv, image);
  check("asks when there are two cards", found.status === "check" && found.reason === "several" && found.documents.length === 2, JSON.stringify(found));
}
{
  const found = DocDetect.detect(cv, scene(TABLE, 5));
  check("finds nothing on an empty table", found.status === "none", found.status);
}
{
  const image = scene([200, 196, 188], 9);
  drawSheet(image, points([300, 330], [900, 300], [910, 590], [310, 620]), phone);
  const found = DocDetect.detect(cv, image);
  check("does not take a phone for a document", found.status !== "sure", found.status);
}
{
  const image = scene(TABLE, 11);
  drawSheet(image, points([700, 250], [1420, 230], [1440, 690], [690, 700]), card);
  const found = DocDetect.detect(cv, image);
  check("asks when the card runs out of the photo", found.status !== "sure", found.status);
}

if (failed > 0) {
  console.error(`${failed} document checks failed`);
  process.exit(1);
}
