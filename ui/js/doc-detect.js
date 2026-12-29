// Finds sheets of paper and cards in a photo. A classic script that runs in the detection worker,
// after opencv.js and doc-geometry.js. Everything here works on a small copy of the photo.
(() => {
  const G = globalThis.DocGeometry;

  /** Long side, in pixels, of the copy used to look for outlines. */
  const SEARCH_SIZE = 800;
  /** Smallest share of the picture a document may cover. */
  const MIN_AREA = 0.03;
  const MAX_AREA = 0.985;
  /** Long side divided by short side. Long receipts are about 3. */
  const MAX_ASPECT = 3.4;
  /** Border quality from which the crop is used without asking, and from which it is worth showing. */
  const SURE = 0.88;
  const POSSIBLE = 0.5;
  /** Color step (0-255) across a border that counts as a visible edge. */
  const EDGE_STEP = 5;
  const SAMPLES = 60;

  /** Collects OpenCV objects and frees them together, also when a step fails. */
  function withScope(run) {
    const owned = [];
    const keep = (obj) => {
      owned.push(obj);
      return obj;
    };
    try {
      return run(keep);
    } finally {
      for (const obj of owned) obj.delete();
    }
  }

  /** Smoothed Lab channels as plain arrays, so that sampling along lines is cheap. */
  function labPlanes(cv, rgb, blur) {
    return withScope((keep) => {
      const smooth = keep(new cv.Mat());
      const lab = keep(new cv.Mat());
      cv.GaussianBlur(rgb, smooth, new cv.Size(blur, blur), 0);
      cv.cvtColor(smooth, lab, cv.COLOR_RGB2Lab);
      const { data } = lab;
      const count = lab.rows * lab.cols;
      const L = new Uint8Array(count);
      const a = new Uint8Array(count);
      const b = new Uint8Array(count);
      for (let i = 0, k = 0; i < count; i += 1, k += 3) {
        L[i] = data[k];
        a[i] = data[k + 1];
        b[i] = data[k + 2];
      }
      return { L, a, b, w: lab.cols, h: lab.rows };
    });
  }

  /** Bilinear sample of the three channels, written into `out`. False when outside the picture. */
  function sample(p, x, y, out) {
    if (x < 0 || y < 0 || x > p.w - 1.001 || y > p.h - 1.001) return false;
    const x0 = x | 0;
    const y0 = y | 0;
    const fx = x - x0;
    const fy = y - y0;
    const i = y0 * p.w + x0;
    const w00 = (1 - fx) * (1 - fy);
    const w10 = fx * (1 - fy);
    const w01 = (1 - fx) * fy;
    const w11 = fx * fy;
    const j = i + p.w;
    out[0] = p.L[i] * w00 + p.L[i + 1] * w10 + p.L[j] * w01 + p.L[j + 1] * w11;
    out[1] = p.a[i] * w00 + p.a[i + 1] * w10 + p.a[j] * w01 + p.a[j + 1] * w11;
    out[2] = p.b[i] * w00 + p.b[i + 1] * w10 + p.b[j] * w01 + p.b[j + 1] * w11;
    return true;
  }

  // Color differences matter more than brightness: shadows change brightness, borders change both.
  const step = (p, q) => Math.hypot(p[0] - q[0], 1.6 * (p[1] - q[1]), 1.6 * (p[2] - q[2]));

  /** Unit vector pointing out of the quad across side `i`. */
  function outward(quad, i) {
    const a = quad[i];
    const b = quad[(i + 1) % 4];
    const len = G.distance(a, b) || 1;
    const n = { x: (b.y - a.y) / len, y: -(b.x - a.x) / len };
    const c = G.center(quad);
    const mid = { x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 };
    return (mid.x - c.x) * n.x + (mid.y - c.y) * n.y >= 0 ? n : { x: -n.x, y: -n.y };
  }

  const average = (list) => (list.length > 0 ? list.reduce((s, v) => s + v, 0) / list.length : 0);

  /** How well one side of the quad lies on a real border in the photo. */
  function measureSide(planes, quad, i) {
    const a = quad[i];
    const b = quad[(i + 1) % 4];
    const n = outward(quad, i);
    const inner = [0, 0, 0];
    const outer = [0, 0, 0];
    const deepIn = [0, 0, 0];
    const deepOut = [0, 0, 0];
    const hits = [];
    const diffs = [];
    const insideL = [];
    const outsideL = [];
    let offPicture = 0;
    for (let k = 0; k < SAMPLES; k += 1) {
      const t = 0.07 + (0.86 * k) / (SAMPLES - 1);
      const x = a.x + (b.x - a.x) * t;
      const y = a.y + (b.y - a.y) * t;
      if (x < 2 || y < 2 || x > planes.w - 3 || y > planes.h - 3) {
        offPicture += 1;
        continue;
      }
      let best = 0;
      for (let d = -2.5; d <= 2.5; d += 0.5) {
        if (
          sample(planes, x + n.x * (d - 1.5), y + n.y * (d - 1.5), inner) &&
          sample(planes, x + n.x * (d + 1.5), y + n.y * (d + 1.5), outer)
        ) {
          best = Math.max(best, step(inner, outer));
        }
      }
      let across = 0;
      if (
        sample(planes, x - n.x * 6, y - n.y * 6, deepIn) &&
        sample(planes, x + n.x * 6, y + n.y * 6, deepOut)
      ) {
        across = step(deepIn, deepOut);
        diffs.push([deepIn[0] - deepOut[0], deepIn[1] - deepOut[1], deepIn[2] - deepOut[2]]);
        insideL.push(deepIn[0]);
        outsideL.push(deepOut[0]);
      }
      hits.push(best >= EDGE_STEP && best >= 0.25 * across);
    }

    // Judge only the visible part; a side that leaves the picture is reported separately.
    const support = hits.length > 0 ? hits.filter(Boolean).length / hits.length : 0;
    let gap = 0;
    let run = 0;
    for (const hit of hits) {
      run = hit ? 0 : run + 1;
      gap = Math.max(gap, run);
    }
    // A real border separates the same two surfaces along its whole length, so the color
    // change keeps its direction. Wood grain and printed text do not.
    let sum = [0, 0, 0];
    let total = 0;
    for (const d of diffs) {
      sum = [sum[0] + d[0], sum[1] + d[1], sum[2] + d[2]];
      total += Math.hypot(...d);
    }
    const third = Math.max(1, Math.round(diffs.length / 3));
    const steady = total > 0 ? Math.hypot(...sum) / total : 0;
    return {
      support,
      gap: gap / SAMPLES,
      steady,
      // Mean color change near the start and near the end: a shadow can make them differ.
      change: [diffs.slice(0, third), diffs.slice(-third)].map((part) =>
        [0, 1, 2].map((c) => average(part.map((d) => d[c]))),
      ),
      insideL: average(insideL),
      outsideL: average(outsideL),
      off: offPicture / SAMPLES,
    };
  }

  function plausibleShape(quad, w, h) {
    if (!quad.every((p) => Number.isFinite(p.x) && Number.isFinite(p.y))) return false;
    if (!G.isConvex(quad)) return false;
    const share = G.area(quad) / (w * h);
    if (share < MIN_AREA || share > MAX_AREA) return false;
    const slackX = w * 0.06;
    const slackY = h * 0.06;
    if (quad.some((p) => p.x < -slackX || p.y < -slackY || p.x > w + slackX || p.y > h + slackY)) return false;
    const corner = G.angles(quad);
    if (corner.some((v) => v < 38 || v > 142)) return false;
    const [s0, s1, s2, s3] = quad.map((p, i) => G.distance(p, quad[(i + 1) % 4]));
    if (Math.min(s0, s1, s2, s3) < 0.06 * Math.max(w, h)) return false;
    // Opposite sides of a flat sheet differ only through perspective.
    if (Math.max(s0 / s2, s2 / s0, s1 / s3, s3 / s1) > 2.4) return false;
    const aspect = G.trueAspect(quad, w, h);
    return Math.max(aspect, 1 / aspect) <= MAX_ASPECT;
  }

  /**
   * How much of the border along side `i` keeps going past the corner at its `end` (0 start, 1 end),
   * from 0 to 1. When the borders at both ends of a side go on, so does the sheet, and that side
   * is a line of print rather than the edge of the sheet.
   */
  function runsPastCorner(planes, quad, i, end, change) {
    const from = quad[(i + end) % 4];
    const other = quad[(i + 1 - end) % 4];
    const along = lineThrough(other, from);
    const n = outward(quad, i);
    const strength = change[0] ** 2 + change[1] ** 2 + change[2] ** 2;
    const inner = [0, 0, 0];
    const outer = [0, 0, 0];
    let hits = 0;
    let count = 0;
    for (let d = 5; d <= 17; d += 1) {
      const x = from.x + along.dx * d;
      const y = from.y + along.dy * d;
      count += 1;
      let best = 0;
      for (let e = -2; e <= 2; e += 0.5) {
        if (
          sample(planes, x + n.x * (e - 1.5), y + n.y * (e - 1.5), inner) &&
          sample(planes, x + n.x * (e + 1.5), y + n.y * (e + 1.5), outer)
        ) {
          best = Math.max(best, step(inner, outer));
        }
      }
      if (best < EDGE_STEP) continue;
      if (strength < 60) {
        hits += 1;
      } else if (
        sample(planes, x - n.x * 5, y - n.y * 5, inner) &&
        sample(planes, x + n.x * 5, y + n.y * 5, outer)
      ) {
        const same = inner.reduce((total, v, c) => total + (v - outer[c]) * change[c], 0) / strength;
        if (same > 0.4 && same < 2.5) hits += 1;
      }
    }
    return hits / count;
  }

  function measureQuad(planes, points) {
    const quad = G.orderCorners(points);
    if (!plausibleShape(quad, planes.w, planes.h)) return null;
    const sides = [0, 1, 2, 3].map((i) => measureSide(planes, quad, i));
    if (sides.some((s) => s.off > 0.6)) return null;
    const quality = sides.map((s) => s.support * (0.55 + 0.45 * s.steady) * (1 - 0.3 * s.off));
    const mean = quality.reduce((s, v) => s + v, 0) / 4;
    const worst = Math.min(...quality);
    const partial = [0, 1, 2, 3].some((i) => {
      const before = (i + 3) % 4;
      const after = (i + 1) % 4;
      const first = runsPastCorner(planes, quad, before, 1, sides[before].change[1]);
      if (first < 0.4) return false;
      const second = runsPastCorner(planes, quad, after, 0, sides[after].change[0]);
      return Math.min(first, second) >= 0.4 && Math.max(first, second) >= 0.75;
    });
    const border = (0.5 * mean + 0.5 * worst) * (partial ? 0.7 : 1);
    return { quad, sides, border, partial, share: G.area(quad) / (planes.w * planes.h) };
  }

  const crossing = (p, q) => {
    // Lines are {x, y, dx, dy} with a unit direction.
    const det = p.dx * q.dy - p.dy * q.dx;
    if (Math.abs(det) < 0.2) return null;
    const t = ((q.x - p.x) * q.dy - (q.y - p.y) * q.dx) / det;
    return { x: p.x + p.dx * t, y: p.y + p.dy * t };
  };

  const lineThrough = (a, b) => {
    const len = G.distance(a, b) || 1;
    return { x: a.x, y: a.y, dx: (b.x - a.x) / len, dy: (b.y - a.y) / len, len };
  };

  /** Quads that follow a closed outline: its four main corners, and its four longest sides extended. */
  function quadsFromContour(cv, contour, out) {
    withScope((keep) => {
      const hull = keep(new cv.Mat());
      cv.convexHull(contour, hull, false, true);
      const perimeter = cv.arcLength(hull, true);
      const read = (mat) => {
        const pts = [];
        for (let i = 0; i < mat.rows; i += 1) pts.push({ x: mat.data32S[i * 2], y: mat.data32S[i * 2 + 1] });
        return pts;
      };
      for (const eps of [0.01, 0.02, 0.035, 0.055]) {
        const poly = keep(new cv.Mat());
        cv.approxPolyDP(hull, poly, eps * perimeter, true);
        if (poly.rows === 4) {
          out.push(read(poly));
          break;
        }
        if (poly.rows < 4) break;
      }
      const poly = keep(new cv.Mat());
      cv.approxPolyDP(hull, poly, 0.006 * perimeter, true);
      const pts = read(poly);
      if (pts.length < 4) return;
      const sides = pts.map((p, i) => ({ ...lineThrough(p, pts[(i + 1) % pts.length]), i }));
      const longest = [...sides].sort((a, b) => b.len - a.len).slice(0, 4).sort((a, b) => a.i - b.i);
      const corners = longest.map((s, i) => crossing(s, longest[(i + 1) % 4]));
      if (corners.every(Boolean)) out.push(corners);
    });
  }

  function outlinesOf(cv, mask, minArea, out) {
    withScope((keep) => {
      const contours = keep(new cv.MatVector());
      const hierarchy = keep(new cv.Mat());
      cv.findContours(mask, contours, hierarchy, cv.RETR_LIST, cv.CHAIN_APPROX_SIMPLE);
      for (let i = 0; i < contours.size(); i += 1) {
        const contour = contours.get(i);
        const box = cv.boundingRect(contour);
        // Compare the bounding box first: broken outlines have almost no area of their own.
        if (box.width * box.height >= minArea) quadsFromContour(cv, contour, out);
        contour.delete();
      }
    });
  }

  /** Joins line pieces that lie on the same straight line. */
  function mergeLines(segments) {
    const lines = [];
    for (const seg of [...segments].sort((a, b) => b.len - a.len)) {
      const mid = { x: seg.x + (seg.dx * seg.len) / 2, y: seg.y + (seg.dy * seg.len) / 2 };
      const same = lines.find((l) => {
        const turn = Math.abs(l.dx * seg.dy - l.dy * seg.dx);
        const off = Math.abs((mid.x - l.x) * l.dy - (mid.y - l.y) * l.dx);
        return turn < 0.05 && off < 4;
      });
      if (same) same.total += seg.len;
      else lines.push({ ...seg, total: seg.len });
    }
    return lines.sort((a, b) => b.total - a.total);
  }

  /** Quads built from straight lines. Still works when a finger hides a corner or part of a side. */
  function quadsFromLines(cv, edges, planes, out) {
    const lines = withScope((keep) => {
      const found = keep(new cv.Mat());
      const min = Math.max(planes.w, planes.h) * 0.07;
      cv.HoughLinesP(edges, found, 1, Math.PI / 360, 40, min, 8);
      const segments = [];
      for (let i = 0; i < found.rows; i += 1) {
        const [x1, y1, x2, y2] = found.data32S.subarray(i * 4, i * 4 + 4);
        segments.push(lineThrough({ x: x1, y: y1 }, { x: x2, y: y2 }));
      }
      return mergeLines(segments).slice(0, 18);
    });

    const facing = [];
    for (let i = 0; i < lines.length; i += 1) {
      for (let j = i + 1; j < lines.length; j += 1) {
        const turn = Math.abs(lines[i].dx * lines[j].dy - lines[i].dy * lines[j].dx);
        if (turn < 0.6) facing.push([lines[i], lines[j]]);
      }
    }
    const rough = [];
    for (let i = 0; i < facing.length; i += 1) {
      for (let j = i + 1; j < facing.length; j += 1) {
        const [a, c] = facing[i];
        const [b, d] = facing[j];
        if (a === b || a === d || c === b || c === d) continue;
        const corners = [crossing(a, b), crossing(b, c), crossing(c, d), crossing(d, a)];
        if (!corners.every(Boolean)) continue;
        const quad = G.orderCorners(corners);
        if (!plausibleShape(quad, planes.w, planes.h)) continue;
        // Cheap first test: enough of the outline has to be covered by the lines themselves.
        const outline = quad.reduce((s, p, k) => s + G.distance(p, quad[(k + 1) % 4]), 0);
        rough.push({ quad, cover: Math.min(1, (a.total + b.total + c.total + d.total) / outline) });
      }
    }
    rough.sort((a, b) => b.cover - a.cover);
    for (const r of rough.slice(0, 250)) out.push(r.quad);
  }

  /** Every four-cornered outline worth measuring, from several views of the same photo. */
  function proposeQuads(cv, rgb, planes) {
    const quads = [];
    withScope((keep) => {
      const { w, h } = planes;
      const minArea = MIN_AREA * w * h;
      const kernel3 = keep(cv.getStructuringElement(cv.MORPH_RECT, new cv.Size(3, 3)));
      const kernel7 = keep(cv.getStructuringElement(cv.MORPH_RECT, new cv.Size(7, 7)));
      const smooth = keep(new cv.Mat());
      cv.medianBlur(rgb, smooth, 5);
      const gray = keep(new cv.Mat());
      cv.cvtColor(smooth, gray, cv.COLOR_RGB2GRAY);
      cv.GaussianBlur(gray, gray, new cv.Size(5, 5), 0);
      const lab = keep(new cv.Mat());
      cv.cvtColor(smooth, lab, cv.COLOR_RGB2Lab);
      const channels = keep(new cv.MatVector());
      cv.split(lab, channels);
      const colorA = keep(channels.get(1));
      const colorB = keep(channels.get(2));

      const views = [
        [gray, 8, 24],
        [gray, 20, 60],
        [gray, 50, 150],
        [colorA, 6, 18],
        [colorB, 6, 18],
      ];
      const all = keep(cv.Mat.zeros(h, w, cv.CV_8UC1));
      views.forEach(([plane, low, high], index) => {
        const edges = keep(new cv.Mat());
        cv.Canny(plane, edges, low, high, 3, true);
        if (index > 0) cv.bitwise_or(all, edges, all);
        quadsFromLines(cv, edges, planes, quads);
        const joined = keep(new cv.Mat());
        cv.dilate(edges, joined, kernel3);
        outlinesOf(cv, joined, minArea, quads);
        cv.morphologyEx(edges, joined, cv.MORPH_CLOSE, kernel7);
        outlinesOf(cv, joined, minArea, quads);
      });
      quadsFromLines(cv, all, planes, quads);

      // Filled areas: a light sheet on a dark table, or a colored card on a gray one.
      for (const plane of [gray, colorA, colorB]) {
        const mask = keep(new cv.Mat());
        const level = cv.threshold(plane, mask, 0, 255, cv.THRESH_BINARY | cv.THRESH_OTSU);
        for (const shift of [-18, 0, 18]) {
          if (shift !== 0 && plane !== gray) continue;
          cv.threshold(plane, mask, level + shift, 255, cv.THRESH_BINARY);
          cv.morphologyEx(mask, mask, cv.MORPH_OPEN, kernel7);
          outlinesOf(cv, mask, minArea, quads);
          cv.bitwise_not(mask, mask);
          outlinesOf(cv, mask, minArea, quads);
        }
      }
    });
    return quads;
  }

  function overlap(a, b) {
    // Share of the smaller quad inside the other one, on a coarse grid.
    const [small, big] = G.area(a) < G.area(b) ? [a, b] : [b, a];
    let inside = 0;
    let total = 0;
    for (let u = 0.05; u < 1; u += 0.1) {
      for (let v = 0.05; v < 1; v += 0.1) {
        const top = { x: small[0].x + (small[1].x - small[0].x) * u, y: small[0].y + (small[1].y - small[0].y) * u };
        const low = { x: small[3].x + (small[2].x - small[3].x) * u, y: small[3].y + (small[2].y - small[3].y) * u };
        total += 1;
        if (G.contains(big, { x: top.x + (low.x - top.x) * v, y: top.y + (low.y - top.y) * v })) inside += 1;
      }
    }
    return { small: inside / total, both: (inside / total) * (G.area(small) / G.area(big)) };
  }

  /** What the area inside the quad looks like: printed, blank paper, or a dark object. */
  function measureInside(cv, rgb, quad) {
    return withScope((keep) => {
      const size = 240;
      const from = keep(cv.matFromArray(4, 1, cv.CV_32FC2, quad.flatMap((p) => [p.x, p.y])));
      const to = keep(cv.matFromArray(4, 1, cv.CV_32FC2, [0, 0, size, 0, size, size, 0, size]));
      const transform = keep(cv.getPerspectiveTransform(from, to));
      const flat = keep(new cv.Mat());
      cv.warpPerspective(rgb, flat, transform, new cv.Size(size, size), cv.INTER_LINEAR);
      const gray = keep(new cv.Mat());
      cv.cvtColor(flat, gray, cv.COLOR_RGB2GRAY);
      const soft = keep(new cv.Mat());
      cv.GaussianBlur(gray, soft, new cv.Size(31, 31), 0);
      const share = (x0, y0, x1, y1) => {
        let marks = 0;
        let light = 0;
        for (let y = y0; y < y1; y += 1) {
          for (let x = x0; x < x1; x += 1) {
            const i = y * size + x;
            light += gray.data[i];
            if (Math.abs(gray.data[i] - soft.data[i]) > 14 + 0.06 * soft.data[i]) marks += 1;
          }
        }
        const count = (x1 - x0) * (y1 - y0);
        return { marks: marks / count, light: light / count };
      };
      const near = Math.round(size * 0.07);
      return share(near, near, size - near, size - near);
    });
  }

  /** Moves each side onto the strongest border next to it, using the larger copy of the photo. */
  function refine(planes, quad, reach) {
    const inner = [0, 0, 0];
    const outer = [0, 0, 0];
    const lines = [0, 1, 2, 3].map((i) => {
      const a = quad[i];
      const b = quad[(i + 1) % 4];
      const n = outward(quad, i);
      const points = [];
      const count = 120;
      for (let k = 0; k < count; k += 1) {
        const t = 0.08 + (0.84 * k) / (count - 1);
        const x = a.x + (b.x - a.x) * t;
        const y = a.y + (b.y - a.y) * t;
        let best = 0;
        let at = 0;
        for (let d = -reach; d <= reach; d += 0.5) {
          if (
            !sample(planes, x + n.x * (d - 1.5), y + n.y * (d - 1.5), inner) ||
            !sample(planes, x + n.x * (d + 1.5), y + n.y * (d + 1.5), outer)
          ) {
            continue;
          }
          const s = step(inner, outer) * (1 - 0.25 * (Math.abs(d) / reach));
          if (s > best) {
            best = s;
            at = d;
          }
        }
        if (best >= EDGE_STEP) points.push({ t, d: at });
      }
      if (points.length < count * 0.35) return lineThrough(a, b);

      // Fit offset = m * t + c, then drop the points that disagree and fit again.
      let used = points;
      let m = 0;
      let c = 0;
      for (let round = 0; round < 6; round += 1) {
        const size = used.length;
        const mt = used.reduce((s, p) => s + p.t, 0) / size;
        const md = used.reduce((s, p) => s + p.d, 0) / size;
        const tt = used.reduce((s, p) => s + (p.t - mt) ** 2, 0);
        m = tt > 1e-9 ? used.reduce((s, p) => s + (p.t - mt) * (p.d - md), 0) / tt : 0;
        c = md - m * mt;
        const errors = points.map((p) => Math.abs(p.d - (m * p.t + c))).sort((p, q) => p - q);
        const limit = Math.max(0.8, errors[Math.floor(errors.length * 0.6)] * 1.5);
        const next = points.filter((p) => Math.abs(p.d - (m * p.t + c)) <= limit);
        if (next.length < count * 0.25) break;
        used = next;
      }
      // Paper is rarely perfectly straight: keep the bulge of a side instead of cutting it off.
      const bulge = used.map((p) => p.d - (m * p.t + c)).sort((p, q) => p - q)[Math.floor(used.length * 0.85)];
      const shift = Math.min(Math.max(bulge, 0), reach / 2) + 0.4;
      const at = (t) => {
        const d = m * t + c + shift;
        return { x: a.x + (b.x - a.x) * t + n.x * d, y: a.y + (b.y - a.y) * t + n.y * d };
      };
      return lineThrough(at(0), at(1));
    });
    const corners = [0, 1, 2, 3].map((i) => crossing(lines[(i + 3) % 4], lines[i]));
    if (!corners.every(Boolean)) return quad;
    const limit = reach * 3;
    if (corners.some((p, i) => G.distance(p, quad[i]) > limit)) return quad;
    return corners;
  }

  /** True when `m` is a box printed on the clearly outlined larger sheet `o`, such as a portrait. */
  function isPartOf(m, o) {
    return (
      o.share > 1.6 * m.share &&
      o.sides.every((s) => s.change.every((c) => Math.hypot(...c) >= 10)) &&
      overlap(o.quad, m.quad).small > 0.95
    );
  }

  /**
   * True when a somewhat larger outline around this one is nearly as clear. One side may then lie on
   * a line of text instead of the paper's edge, and the two cannot be told apart safely.
   */
  function hasRival(m, others) {
    return others.some(
      (o) =>
        o.border >= 0.82 &&
        o.share > 1.06 * m.share &&
        o.share < 1.8 * m.share &&
        overlap(o.quad, m.quad).small > 0.97,
    );
  }

  /** Chooses between outlines of the same thing, and between a sheet and the table it lies on. */
  function pickDocuments(planes, measured) {
    const rank = (m) => m.border * m.share ** 0.06;
    const byRank = (a, b) => rank(b) - rank(a);
    const best = measured.filter((m) => m.border >= POSSIBLE - 0.1).sort(byRank).slice(0, 60);
    // An outline can be right on three sides and slightly off on the fourth: pull it into place.
    const settled = best.flatMap((m) => {
      const pulled = measureQuad(planes, refine(planes, m.quad, 9));
      return pulled && pulled.border > m.border ? [pulled] : [m];
    });
    const ranked = settled
      .filter((m) => m.border >= POSSIBLE)
      .map((m) => ({ ...m, nested: settled.some((o) => o.border >= 0.8 && isPartOf(m, o)) }))
      .sort(byRank);
    const chosen = [];
    for (const m of ranked) {
      if (chosen.length >= 6) break;
      const clash = chosen.find((c) => overlap(c.quad, m.quad).small > 0.25);
      if (!clash) chosen.push({ ...m, rival: hasRival(m, settled) });
    }
    return chosen;
  }

  function judge(cv, rgb, planes, m) {
    const inside = measureInside(cv, rgb, m.quad);
    const aspect = G.trueAspect(m.quad, planes.w, planes.h);
    const long = Math.max(aspect, 1 / aspect);
    const rim = m.sides.reduce((s, v) => s + v.insideL, 0) / 4;
    const surround = Math.max(...m.sides.map((s) => s.outsideL));
    const off = Math.max(...m.sides.map((s) => s.off));
    let doubt = null;
    // Phones and screens: long and dark, or a dark frame around something brighter.
    if (long > 1.75 && (rim < 62 || rim < 0.75 * inside.light)) doubt = "object";
    else if (rim < 62 && inside.light > 1.6 * rim) doubt = "object";
    else if (off > 0.02) doubt = "cut";
    else if (inside.marks < 0.004) doubt = inside.light < 110 ? "object" : "blank";
    // A tiny find is often a portrait or stamp on a larger sheet that was missed.
    // A lit phone on a black table looks like a long sheet. Ask in both cases.
    else if (m.border < SURE || m.nested || m.rival || m.share < 0.05 || (long > 1.9 && surround < 60)) doubt = "weak";
    const covered = m.sides.some((s) => s.gap > 0.12) && doubt === null;
    return { ...m, ...inside, aspect, rim, doubt, covered };
  }

  /** Text-like pieces of the page: ink joined along the reading direction into flat boxes. */
  function textLines(cv, ink) {
    return withScope((keep) => {
      const joined = keep(new cv.Mat());
      const bar = keep(cv.getStructuringElement(cv.MORPH_RECT, new cv.Size(15, 1)));
      cv.morphologyEx(ink, joined, cv.MORPH_CLOSE, bar);
      const contours = keep(new cv.MatVector());
      const hierarchy = keep(new cv.Mat());
      cv.findContours(joined, contours, hierarchy, cv.RETR_EXTERNAL, cv.CHAIN_APPROX_SIMPLE);
      const boxes = [];
      for (let i = 0; i < contours.size(); i += 1) {
        const contour = contours.get(i);
        const box = cv.boundingRect(contour);
        contour.delete();
        // Thin boxes are ruled lines, tall ones are pictures or several lines stuck together.
        if (box.height >= 6 && box.height <= 60 && box.width >= 4 * box.height) boxes.push(box);
      }
      return boxes;
    });
  }

  /**
   * Compares the ink above and below the body of the small letters. Latin text, and Vietnamese
   * even more, has more strokes and accents above than below. Returns -1 (upside down) to 1.
   */
  function uprightScore(ink, boxes) {
    let above = 0;
    let below = 0;
    let lines = 0;
    for (const box of boxes) {
      const pad = Math.round(box.height * 0.35);
      const top = Math.max(0, box.y - pad);
      const bottom = Math.min(ink.rows, box.y + box.height + pad);
      const rows = [];
      for (let y = top; y < bottom; y += 1) {
        let sum = 0;
        for (let x = box.x; x < box.x + box.width; x += 1) if (ink.data[y * ink.cols + x]) sum += 1;
        rows.push(sum);
      }
      const level = Math.max(...rows) * 0.5;
      const first = rows.findIndex((v) => v >= level);
      const last = rows.length - 1 - [...rows].reverse().findIndex((v) => v >= level);
      if (last - first < 3) continue;
      above += rows.slice(0, first).reduce((s, v) => s + v, 0);
      below += rows.slice(last + 1).reduce((s, v) => s + v, 0);
      lines += 1;
    }
    return { lines, score: above + below > 0 ? (above - below) / (above + below) : 0 };
  }

  /** Clockwise turn (0, 90, 180 or 270) that makes the text in the quad readable; 0 when unsure. */
  function findTurn(cv, image, fractions) {
    return withScope((keep) => {
      const quad = G.toPixels(fractions, image.width, image.height);
      const aspect = G.cropAspect(quad, image.width, image.height);
      const long = 1000;
      const w = Math.round(aspect >= 1 ? long : long * aspect);
      const h = Math.round(aspect >= 1 ? long / aspect : long);
      const rgba = keep(cv.matFromImageData(image));
      const from = keep(cv.matFromArray(4, 1, cv.CV_32FC2, quad.flatMap((p) => [p.x, p.y])));
      const to = keep(cv.matFromArray(4, 1, cv.CV_32FC2, [0, 0, w, 0, w, h, 0, h]));
      const flat = keep(new cv.Mat());
      const transform = keep(cv.getPerspectiveTransform(from, to));
      cv.warpPerspective(rgba, flat, transform, new cv.Size(w, h), cv.INTER_LINEAR, cv.BORDER_REPLICATE);
      const gray = keep(new cv.Mat());
      cv.cvtColor(flat, gray, cv.COLOR_RGBA2GRAY);
      const soft = keep(new cv.Mat());
      cv.GaussianBlur(gray, soft, new cv.Size(41, 41), 0);
      const darkInk = cv.mean(gray)[0] > 110;
      const ink = keep(cv.Mat.zeros(h, w, cv.CV_8UC1));
      const edge = Math.round(long * 0.02);
      for (let y = edge; y < h - edge; y += 1) {
        for (let x = edge; x < w - edge; x += 1) {
          const i = y * w + x;
          const diff = darkInk ? soft.data[i] - gray.data[i] : gray.data[i] - soft.data[i];
          if (diff > 10 + 0.1 * soft.data[i]) ink.data[i] = 255;
        }
      }
      const turned = keep(cv.Mat.zeros(w, h, cv.CV_8UC1));
      for (let y = 0; y < h; y += 1) {
        for (let x = 0; x < w; x += 1) turned.data[x * h + (h - 1 - y)] = ink.data[y * w + x];
      }
      const flatBoxes = textLines(cv, ink);
      const turnedBoxes = textLines(cv, turned);
      const length = (boxes) => boxes.reduce((s, b) => s + b.width, 0);
      const across = length(flatBoxes);
      const upward = length(turnedBoxes);
      let base = 0;
      const clear = turnedBoxes.length >= 2 || turnedBoxes.some((b) => b.width >= 8 * b.height);
      if (upward > 1.6 * across && clear) base = 90;
      else if (across < 1.6 * upward) return 0;
      const { lines, score } = base === 90 ? uprightScore(turned, turnedBoxes) : uprightScore(ink, flatBoxes);
      return lines >= 3 && score < -0.12 ? base + 180 : base;
    });
  }

  /**
   * `image` is ImageData-like RGBA. Returns quads as fractions of the picture:
   * status "sure" (safe to crop), "check" (show it, let the person decide) or "none".
   */
  function detect(cv, image) {
    return withScope((keep) => {
      const rgba = keep(cv.matFromImageData(image));
      const full = keep(new cv.Mat());
      cv.cvtColor(rgba, full, cv.COLOR_RGBA2RGB);
      const scale = Math.min(1, SEARCH_SIZE / Math.max(image.width, image.height));
      const small = keep(new cv.Mat());
      const size = new cv.Size(Math.round(image.width * scale), Math.round(image.height * scale));
      cv.resize(full, small, size, 0, 0, cv.INTER_AREA);

      const planes = labPlanes(cv, small, 3);
      const measured = [];
      const seen = new Set();
      for (const points of proposeQuads(cv, small, planes)) {
        const quad = G.orderCorners(points);
        const key = quad.map((p) => `${Math.round(p.x / 2)},${Math.round(p.y / 2)}`).join();
        if (seen.has(key)) continue;
        seen.add(key);
        const m = measureQuad(planes, quad);
        if (m) measured.push(m);
      }

      const fine = labPlanes(cv, full, 3);
      const found = pickDocuments(planes, measured)
        .map((m) => judge(cv, small, planes, m))
        .map((m) => {
          const big = m.quad.map((p) => ({ x: p.x / scale, y: p.y / scale }));
          return { ...m, quad: G.toFractions(refine(fine, big, Math.max(4, Math.max(fine.w, fine.h) * 0.006)), fine.w, fine.h) };
        });

      const good = found.filter((m) => m.doubt === null);
      const result = (status, reason, list) => ({
        status,
        reason,
        covered: Boolean(list[0]?.covered),
        documents: list.map((m) => ({ quad: m.quad, score: m.border, doubt: m.doubt })),
        debug: found,
      });
      // A sheet with only one uncertain side is still a document when counting what is in the photo.
      const listed = found.filter((m) => m.doubt === null || (m.doubt === "weak" && m.rival));
      if (good.length > 0 && listed.length > 1) return result("check", "several", listed);
      if (good.length === 1) return result("sure", null, good);
      const possible = found.filter((m) => m.doubt !== "object");
      if (possible.length > 0 && found[0].doubt !== "object") return result("check", possible[0].doubt, possible.slice(0, 1));
      return result("none", found.length > 0 ? "object" : "nothing", []);
    });
  }

  globalThis.DocDetect = { detect, findTurn };
})();
