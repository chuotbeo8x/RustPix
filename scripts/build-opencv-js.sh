#!/usr/bin/env bash
# Rebuilds ui/vendor/opencv.js: only the OpenCV functions the document crop tool calls,
# without eval, so the file is about ten times smaller than the full build.
# Usage: scripts/build-opencv-js.sh
# Needs: emcc (tested with 3.1.6 from Ubuntu 24.04), cmake, python3, curl.
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
work="${OPENCV_WORK_DIR:-$(mktemp -d)}"
# The Python source package carries an unmodified copy of the OpenCV 4.12.0 sources.
url="https://files.pythonhosted.org/packages/a4/63/6861102ec149c3cd298f4d1ea7ce9d6adbc7529221606ff1dab991a19adb/opencv-python-headless-4.12.0.88.tar.gz"
sha256="cfdc017ddf2e59b6c2f53bc12d74b6b0be7ded4ec59083ea70763921af2b6c09"

mkdir -p "$work"
cd "$work"
[ -f opencv.tar.gz ] || curl -fsSL -o opencv.tar.gz "$url"
echo "$sha256  opencv.tar.gz" | sha256sum -c -
tar xzf opencv.tar.gz --strip-components=1 --wildcards '*/opencv/*'

cat > functions.py <<'PY'
core = {'': ['bitwise_not', 'bitwise_or', 'mean', 'split']}
imgproc = {'': ['Canny', 'GaussianBlur', 'HoughLinesP', 'approxPolyDP', 'arcLength', 'boundingRect',
                'convexHull', 'cvtColor', 'dilate', 'findContours', 'getPerspectiveTransform',
                'getStructuringElement', 'medianBlur', 'morphologyEx', 'resize', 'threshold',
                'warpPerspective']}
white_list = makeWhiteList([core, imgproc])
PY

emscripten="${EMSCRIPTEN_ROOT:-$(dirname "$(readlink -f "$(command -v emcc)")")}"
python3 opencv/platforms/js/build_js.py build_js \
  --opencv_dir "$work/opencv" --emscripten_dir "$emscripten" --build_wasm --config "$work/functions.py" \
  --build_flags="-s DYNAMIC_EXECUTION=0" \
  --cmake_option="-DBUILD_LIST=core,imgproc,js" --cmake_option="-DWITH_ITT=OFF"

mkdir -p "$root/ui/vendor"
{
  echo "/* OpenCV 4.12.0, https://opencv.org, Apache-2.0. Built by scripts/build-opencv-js.sh. */"
  cat build_js/bin/opencv.js
} > "$root/ui/vendor/opencv.js"
cp opencv/LICENSE "$root/ui/vendor/opencv-LICENSE.txt"
echo "[OK] $(wc -c < "$root/ui/vendor/opencv.js") bytes"
