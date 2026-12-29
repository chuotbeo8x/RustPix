// Quad geometry for the document crop tool. A classic script, because both the page and the
// detection worker load it. A quad is four {x, y} corners: top-left, top-right, bottom-right, bottom-left.
(() => {
  /** Long side divided by short side. A4 and passport pages are close enough to share one entry. */
  const KNOWN_SHAPES = [
    { id: "card", ratio: 85.6 / 53.98 },
    { id: "a4", ratio: Math.SQRT2 },
  ];
  const SNAP_TOLERANCE = 0.035;

  const distance = (a, b) => Math.hypot(a.x - b.x, a.y - b.y);

  function area(quad) {
    let sum = 0;
    for (let i = 0; i < quad.length; i += 1) {
      const a = quad[i];
      const b = quad[(i + 1) % quad.length];
      sum += a.x * b.y - b.x * a.y;
    }
    return Math.abs(sum) / 2;
  }

  function center(quad) {
    return {
      x: quad.reduce((s, p) => s + p.x, 0) / quad.length,
      y: quad.reduce((s, p) => s + p.y, 0) / quad.length,
    };
  }

  /** Clockwise on screen, starting at the corner nearest the top-left of the picture. */
  function orderCorners(points) {
    const c = center(points);
    const sorted = [...points].sort((a, b) => Math.atan2(a.y - c.y, a.x - c.x) - Math.atan2(b.y - c.y, b.x - c.x));
    // The top side is the one whose outward direction points up the most.
    let best = 0;
    let bestUp = -Infinity;
    for (let i = 0; i < 4; i += 1) {
      const a = sorted[i];
      const b = sorted[(i + 1) % 4];
      const up = (b.x - a.x) / (distance(a, b) || 1);
      if (up > bestUp) {
        bestUp = up;
        best = i;
      }
    }
    return [0, 1, 2, 3].map((k) => sorted[(best + k) % 4]);
  }

  function isConvex(quad) {
    let sign = 0;
    for (let i = 0; i < 4; i += 1) {
      const a = quad[i];
      const b = quad[(i + 1) % 4];
      const c = quad[(i + 2) % 4];
      const cross = (b.x - a.x) * (c.y - b.y) - (b.y - a.y) * (c.x - b.x);
      if (Math.abs(cross) < 1e-6) return false;
      if (sign === 0) sign = Math.sign(cross);
      else if (Math.sign(cross) !== sign) return false;
    }
    return true;
  }

  function angles(quad) {
    return quad.map((p, i) => {
      const a = quad[(i + 3) % 4];
      const b = quad[(i + 1) % 4];
      const dot = (a.x - p.x) * (b.x - p.x) + (a.y - p.y) * (b.y - p.y);
      const cos = dot / (distance(a, p) * distance(b, p) || 1);
      return (Math.acos(Math.max(-1, Math.min(1, cos))) * 180) / Math.PI;
    });
  }

  function contains(quad, point) {
    let inside = false;
    for (let i = 0, j = 3; i < 4; j = i, i += 1) {
      const a = quad[i];
      const b = quad[j];
      if (a.y > point.y !== b.y > point.y && point.x < ((b.x - a.x) * (point.y - a.y)) / (b.y - a.y) + a.x) {
        inside = !inside;
      }
    }
    return inside;
  }

  /**
   * Real width divided by height of the sheet, corrected for the camera angle
   * (Zhang & He, "Whiteboard scanning and image enhancement"). Falls back to the
   * side lengths when the sheet faces the camera and there is nothing to correct.
   */
  function trueAspect(quad, imageWidth, imageHeight) {
    const [tl, tr, br, bl] = quad;
    const flat =
      (distance(tl, tr) + distance(bl, br)) / Math.max(1e-6, distance(tl, bl) + distance(tr, br));
    const u0 = imageWidth / 2;
    const v0 = imageHeight / 2;
    const m1 = [tl.x - u0, tl.y - v0, 1];
    const m2 = [tr.x - u0, tr.y - v0, 1];
    const m3 = [bl.x - u0, bl.y - v0, 1];
    const m4 = [br.x - u0, br.y - v0, 1];
    const cross = (a, b) => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
    const dot = (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    const k2 = dot(cross(m1, m4), m3) / dot(cross(m2, m4), m3);
    const k3 = dot(cross(m1, m4), m2) / dot(cross(m3, m4), m2);
    const n2 = m2.map((v, i) => k2 * v - m1[i]);
    const n3 = m3.map((v, i) => k3 * v - m1[i]);
    const size = Math.max(imageWidth, imageHeight);

    // Without a clear vanishing point in both directions the focal length cannot be measured,
    // so assume the usual phone camera instead.
    let f2 = NaN;
    if (Math.abs(n2[2]) > 0.05 && Math.abs(n3[2]) > 0.05) {
      f2 = -(n2[0] * n3[0] + n2[1] * n3[1]) / (n2[2] * n3[2]);
    }
    const f = Math.sqrt(f2) / size;
    const focal2 = f > 0.6 && f < 2.2 ? f2 : (0.95 * size) ** 2;
    const lengthOf = (n) => Math.sqrt((n[0] ** 2 + n[1] ** 2) / focal2 + n[2] ** 2);
    const ratio = lengthOf(n2) / lengthOf(n3);
    return Number.isFinite(ratio) && ratio > flat / 2.5 && ratio < flat * 2.5 ? ratio : flat;
  }

  /** The known paper or card shape this ratio is within a few percent of, if any. */
  function knownShape(aspect) {
    const long = Math.max(aspect, 1 / aspect);
    const hit = KNOWN_SHAPES.map((s) => ({ ...s, off: Math.abs(long / s.ratio - 1) }))
      .filter((s) => s.off <= SNAP_TOLERANCE)
      .sort((a, b) => a.off - b.off)[0];
    return hit ? { id: hit.id, aspect: aspect >= 1 ? hit.ratio : 1 / hit.ratio } : null;
  }

  /** Width divided by height to crop with. `shape` is "auto" or the id of a known shape. */
  function cropAspect(quad, imageWidth, imageHeight, shape = "auto") {
    const aspect = trueAspect(quad, imageWidth, imageHeight);
    if (shape === "auto") return knownShape(aspect)?.aspect ?? aspect;
    const ratio = KNOWN_SHAPES.find((s) => s.id === shape)?.ratio ?? 1;
    return aspect >= 1 ? ratio : 1 / ratio;
  }

  const toPixels = (quad, w, h) => quad.map((p) => ({ x: p.x * w, y: p.y * h }));
  const toFractions = (quad, w, h) => quad.map((p) => ({ x: p.x / w, y: p.y / h }));

  globalThis.DocGeometry = {
    distance,
    area,
    center,
    orderCorners,
    isConvex,
    angles,
    contains,
    trueAspect,
    knownShape,
    cropAspect,
    toPixels,
    toFractions,
  };
})();
