import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";

// Loaded as text because ui/ has no package.json to mark its files as modules.
const file = path.resolve(import.meta.dirname, "../ui/js/ratio-groups.js");
const source = fs.readFileSync(file, "utf8");
const { ratioOf, ratioOfItem, countRatios, filterByRatio } = await import(
  `data:text/javascript,${encodeURIComponent(source)}`
);

for (const [w, h, expected] of [
  [1080, 1080, "1:1"],
  [4000, 3000, "4:3"],
  [6000, 4000, "3:2"],
  [1920, 1080, "16:9"],
  [1366, 768, "16:9"],
  [1920, 1088, "16:9"],
  [3024, 4032, "3:4"],
  [4000, 6000, "2:3"],
  [1080, 1350, "4:5"],
  [1080, 1920, "9:16"],
  [100, 98, "1:1"],
  [1200, 630, "other"],
  [1170, 2532, "other"],
  [1280, 1024, "other"],
  [0, 0, "other"],
]) {
  assert.equal(ratioOf(w, h), expected, `${w}x${h}`);
}

const queued = (dims) => ({ dims, res: { status: "queued", orig_width: 0, orig_height: 0 } });
const wide = queued([1920, 1080]);
const square = queued([500, 500]);
const unread = queued(undefined);
const broken = queued(null);
// Cropped to a square by the compressor, but the original was wide.
const cropped = { res: { status: "ok", orig_width: 1920, orig_height: 1080, width: 1080, height: 1080 } };
const items = [wide, square, unread, broken, cropped];

assert.equal(ratioOfItem(unread), null);
assert.equal(ratioOfItem(broken), "other");
assert.deepEqual(Object.fromEntries(countRatios(items)), { "16:9": 2, "1:1": 1, other: 1 });
assert.deepEqual(filterByRatio(items, new Set()), items);
assert.deepEqual(filterByRatio(items, new Set(["16:9"])), [wide, cropped]);
assert.deepEqual(filterByRatio(items, new Set(["1:1", "other"])), [square, broken]);

console.log("[OK] Ratio groups");
