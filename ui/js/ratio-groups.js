/** Aspect ratios the queue can be filtered by, as width / height. */
export const RATIOS = {
  "1:1": 1,
  "4:3": 4 / 3,
  "3:2": 3 / 2,
  "16:9": 16 / 9,
  "3:4": 3 / 4,
  "2:3": 2 / 3,
  "4:5": 4 / 5,
  "9:16": 9 / 16,
};
export const OTHER_RATIO = "other";

// Cameras and editors round sizes to whole pixels or blocks, so near misses still count.
const MAX_RELATIVE_ERROR = 0.01;
const MAX_PIXEL_ERROR = 2;

/** The named ratio closest to this size, or "other" when none is close enough. */
export function ratioOf(width, height) {
  if (!(width > 0 && height > 0)) return OTHER_RATIO;
  let best = OTHER_RATIO;
  let bestError = Infinity;
  for (const [id, ratio] of Object.entries(RATIOS)) {
    const pixels = Math.abs(width - height * ratio);
    const error = pixels / width;
    if (error < bestError && (error <= MAX_RELATIVE_ERROR || pixels <= MAX_PIXEL_ERROR)) {
      best = id;
      bestError = error;
    }
  }
  return best;
}

/**
 * Ratio group of a list item, from the original image rather than the compressed one.
 * `item.dims` is undefined until the size has been read, and null when it could not be.
 */
export function ratioOfItem(item) {
  if (item.dims) return ratioOf(item.dims[0], item.dims[1]);
  if (item.dims === null) return OTHER_RATIO;
  if (item.res.orig_width > 0) return ratioOf(item.res.orig_width, item.res.orig_height);
  return item.res.status === "queued" ? null : OTHER_RATIO;
}

/** How many items each ratio group holds. Groups without items are left out. */
export function countRatios(items) {
  const counts = new Map();
  for (const item of items) {
    const id = ratioOfItem(item);
    if (id) counts.set(id, (counts.get(id) || 0) + 1);
  }
  return counts;
}

/** Items in the selected groups, or every item when nothing is selected. */
export function filterByRatio(items, selected) {
  return selected.size === 0 ? items : items.filter((item) => selected.has(ratioOfItem(item)));
}
