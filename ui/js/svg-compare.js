// Draws two SVG files and checks that they look the same.

const SIZES = [64, 256, 1024];
const BACKGROUNDS = ["#ffffff", "#0f172a"];
/** Channel difference (0-255) from which a pixel counts as visibly different. */
const PIXEL_DELTA = 48;
/** Largest share of different pixels that still counts as the same picture. */
const MAX_DIFFERENT = 0.001;

export function svgDataUrl(svg) {
  return `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`;
}

async function loadSvg(svg) {
  const img = new Image();
  img.src = svgDataUrl(svg);
  try {
    await img.decode();
    return img;
  } catch {
    return null;
  }
}

function drawPixels(img, size, background) {
  const canvas = document.createElement("canvas");
  canvas.width = size;
  canvas.height = size;
  const ctx = canvas.getContext("2d", { willReadFrequently: true });
  ctx.fillStyle = background;
  ctx.fillRect(0, 0, size, size);
  ctx.drawImage(img, 0, 0, size, size);
  return ctx.getImageData(0, 0, size, size).data;
}

function looksDifferent(a, b, size) {
  const allowed = size * size * MAX_DIFFERENT;
  let different = 0;
  for (let i = 0; i < a.length; i += 4) {
    if (
      Math.abs(a[i] - b[i]) > PIXEL_DELTA ||
      Math.abs(a[i + 1] - b[i + 1]) > PIXEL_DELTA ||
      Math.abs(a[i + 2] - b[i + 2]) > PIXEL_DELTA
    ) {
      different += 1;
      if (different > allowed) return true;
    }
  }
  return false;
}

/** Returns a function that tells whether another SVG looks the same as `svg`. */
export async function createSvgMatcher(svg) {
  const base = await loadSvg(svg);
  const pixels = new Map();
  return async (other) => {
    if (other === svg) return Boolean(base);
    const img = base && (await loadSvg(other));
    if (!img) return false;
    for (const size of SIZES) {
      for (const background of BACKGROUNDS) {
        const key = `${size}${background}`;
        if (!pixels.has(key)) pixels.set(key, drawPixels(base, size, background));
        if (looksDifferent(pixels.get(key), drawPixels(img, size, background), size)) return false;
      }
    }
    return true;
  };
}
