// Runs document detection away from the page, so the app stays responsive.
/* global importScripts, cv, DocDetect */
importScripts("../vendor/opencv.js", "doc-geometry.js", "doc-detect.js");

const ready = Promise.resolve(cv);

self.onmessage = async ({ data: { id, image } }) => {
  try {
    const lib = await ready;
    const { status, reason, covered, documents } = DocDetect.detect(lib, image);
    self.postMessage({
      id,
      result: {
        status,
        reason,
        covered,
        documents: documents.map((doc) => ({ ...doc, turn: DocDetect.findTurn(lib, image, doc.quad) })),
      },
    });
  } catch (err) {
    // OpenCV throws plain numbers for its own errors.
    self.postMessage({ id, error: err instanceof Error ? err.message : `OpenCV error ${err}` });
  }
};
