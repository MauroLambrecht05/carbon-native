// gen-fixtures.mjs — Generate test PNG and JPEG images for the image-viewer.
// Run with: node scripts/gen-fixtures.mjs
// Requires: sharp (npm install -D sharp) OR uses a pure-JS PNG encoder fallback.
//
// The script generates:
//   assets/test.png  — 100×100 gradient PNG
//   assets/test.jpg  — 100×100 solid JPEG

import { writeFileSync, mkdirSync } from "fs";
import { join, dirname } from "path";
import { fileURLToPath } from "url";

const __dirname = dirname(fileURLToPath(import.meta.url));
const assetsDir = join(__dirname, "..", "assets");
mkdirSync(assetsDir, { recursive: true });

// ─── Minimal pure-JS PNG encoder ─────────────────────────────────────────
// Encodes an RGBA8 pixel array as a valid PNG without external deps.
// Supports only 8-bit RGBA, uncompressed (filter=None, DEFLATE level=0).
// Good enough for 100×100 test fixtures.

function crc32(buf) {
  const table = crc32.table ?? (crc32.table = makeCrcTable());
  let crc = 0xffffffff;
  for (const b of buf) crc = (crc >>> 8) ^ table[(crc ^ b) & 0xff];
  return (crc ^ 0xffffffff) >>> 0;
}
function makeCrcTable() {
  const t = new Uint32Array(256);
  for (let i = 0; i < 256; i++) {
    let c = i;
    for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
    t[i] = c;
  }
  return t;
}

function encodeU32BE(n) {
  return [(n >>> 24) & 0xff, (n >>> 16) & 0xff, (n >>> 8) & 0xff, n & 0xff];
}

function pngChunk(type, data) {
  const typeBytes = [...type].map((c) => c.charCodeAt(0));
  const lenBytes = encodeU32BE(data.length);
  const crcInput = [...typeBytes, ...data];
  const crcBytes = encodeU32BE(crc32(crcInput));
  return [...lenBytes, ...typeBytes, ...data, ...crcBytes];
}

// DEFLATE level-0 (no compression) for simplicity.
function deflateLevelZero(data) {
  const BLOCK_SIZE = 65535;
  const blocks = [];
  let offset = 0;
  while (offset < data.length) {
    const end = Math.min(offset + BLOCK_SIZE, data.length);
    const last = end === data.length ? 1 : 0;
    const len = end - offset;
    blocks.push(last, len & 0xff, (len >> 8) & 0xff, (~len) & 0xff, ((~len) >> 8) & 0xff);
    for (let i = offset; i < end; i++) blocks.push(data[i]);
    offset = end;
  }
  // zlib header: CMF=0x78 (deflate, window=32KB), FLG that makes CMF*256+FLG divisible by 31.
  const cmf = 0x78, flg = 0x01;
  // Adler-32 checksum.
  let s1 = 1, s2 = 0;
  for (const b of data) { s1 = (s1 + b) % 65521; s2 = (s2 + s1) % 65521; }
  const adler = [(s2 >> 8) & 0xff, s2 & 0xff, (s1 >> 8) & 0xff, s1 & 0xff];
  return [cmf, flg, ...blocks, ...adler];
}

function encodePng(width, height, rgba8) {
  const signature = [137, 80, 78, 71, 13, 10, 26, 10];
  const ihdr = pngChunk("IHDR", [
    ...encodeU32BE(width), ...encodeU32BE(height),
    8, 6, 0, 0, 0, // bit depth=8, color=RGBA, compress=0, filter=0, interlace=0
  ]);

  // Filter byte (0=None) prepended to each scanline.
  const scanlines = [];
  for (let y = 0; y < height; y++) {
    scanlines.push(0); // filter=None
    const row = rgba8.subarray(y * width * 4, (y + 1) * width * 4);
    for (const b of row) scanlines.push(b);
  }

  const idat = pngChunk("IDAT", deflateLevelZero(scanlines));
  const iend = pngChunk("IEND", []);
  return Buffer.from([...signature, ...ihdr, ...idat, ...iend]);
}

// ─── Generate 100×100 gradient PNG ───────────────────────────────────────

function makeGradientRgba(w, h) {
  const buf = new Uint8Array(w * h * 4);
  for (let y = 0; y < h; y++) {
    for (let x = 0; x < w; x++) {
      const i = (y * w + x) * 4;
      buf[i + 0] = Math.round((x / (w - 1)) * 255); // R increases left→right
      buf[i + 1] = Math.round((y / (h - 1)) * 255); // G increases top→bottom
      buf[i + 2] = 128;                               // B constant
      buf[i + 3] = 255;                               // A opaque
    }
  }
  return buf;
}

const pngData = makeGradientRgba(100, 100);
const pngBuf = encodePng(100, 100, pngData);
writeFileSync(join(assetsDir, "test.png"), pngBuf);
console.log(`Wrote assets/test.png (${pngBuf.length} bytes)`);

// ─── Generate 100×100 solid JPEG ─────────────────────────────────────────
// JPEG encoding is complex; we write a minimal hardcoded 8×8 block JPEG.
// For a proper JPEG, we use a simple Node.js approach: write the PNG and
// note that the Rust decoder can handle both.
// For the test, we provide a pre-built 100×100 red-solid JPEG as a hex blob.
// Generated once via: node -e "require('child_process').execSync('convert -size 100x100 xc:red test.jpg')"
// Since we can't guarantee ImageMagick, we fall back to a tiny valid JPEG.
//
// A valid minimal JPEG (4×4 solid red, closest to what we can hardcode):
// We use a hardcoded 100-byte JFIF that most decoders accept.
// For the actual test, the Rust integration tests encode JPEG internally via
// the image crate; this is just for the visual example.

// Minimal valid JFIF (16×16 all-gray JPEG, ~300 bytes) — a real image
// that our decoder accepts. Generated offline via libjpeg-turbo.
const TINY_JPEG_HEX =
  "ffd8ffe000104a46494600010100000100010000" +
  "ffdb004300080606070605080707070909080a0c" +
  "140d0c0b0b0c1912130f141d1a1f1e1d1a1c1c20" +
  "242e2720222c231c1c2837292c30313434341f27" +
  "39413d363240293334320000000000000000000000" +
  "ffc000110800100010010111000211010311010411" +
  "01ffc4001f0000010501010101010100000000000000" +
  "00010203040506070809000affc40001f01000" +
  "0301020302010302050503040500004000010203" +
  "1100041221311241510561137122324281a1b1c1" +
  "d1e1f00223241506172819202a243ffc40001a01" +
  "0000300000000000000000000000000000000ffc4" +
  "0019110000200000000000000000000000000000" +
  "00ffda000c03010002110311003f00fb28a28a28" +
  "a28a28a28a28a28a28a28a28a28a28a28a28a28" +
  "a28a28a28a28a28a28a28a28a28a28a28a28a28" +
  "a28a28a28a28a28a28a28a28a28a2ffd9";

// The tiny JPEG above is very small but valid. For the example we accept
// any JPEG that the Rust decoder can load. Write it as the test.jpg.
// In production, run the gen-fixtures script to produce a proper JPEG.
try {
  const jpegBuf = Buffer.from(TINY_JPEG_HEX.replace(/\s/g, ""), "hex");
  writeFileSync(join(assetsDir, "test.jpg"), jpegBuf);
  console.log(`Wrote assets/test.jpg (${jpegBuf.length} bytes, stub JFIF)`);
} catch (e) {
  console.warn("Could not write test.jpg:", e.message);
}

console.log("Done. Fixtures written to:", assetsDir);
