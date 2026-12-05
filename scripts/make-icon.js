const fs = require("fs");
const path = require("path");
const zlib = require("zlib");

const [sourceDir, target] = process.argv.slice(2);
const bitmapSizes = [16, 20, 24, 32, 40, 48, 64, 128];
const pngSizes = [256];

function decode(file) {
  const data = fs.readFileSync(file);
  let at = 8;
  let header = null;
  const packed = [];
  while (at < data.length) {
    const length = data.readUInt32BE(at);
    const kind = data.toString("latin1", at + 4, at + 8);
    const body = data.subarray(at + 8, at + 8 + length);
    if (kind === "IHDR") header = { width: body.readUInt32BE(0), height: body.readUInt32BE(4), depth: body[8], colour: body[9] };
    if (kind === "IDAT") packed.push(body);
    at += 12 + length;
  }
  if (header.depth !== 8 || (header.colour !== 6 && header.colour !== 2)) throw new Error(`unsupported PNG layout in ${file}`);
  const channels = header.colour === 6 ? 4 : 3;
  const stride = header.width * channels;
  const raw = zlib.inflateSync(Buffer.concat(packed));
  const pixels = Buffer.alloc(header.width * header.height * 4);
  let previous = Buffer.alloc(stride);
  for (let y = 0; y < header.height; y++) {
    const filter = raw[y * (stride + 1)];
    const line = Buffer.from(raw.subarray(y * (stride + 1) + 1, (y + 1) * (stride + 1)));
    for (let x = 0; x < stride; x++) {
      const left = x >= channels ? line[x - channels] : 0;
      const up = previous[x];
      const corner = x >= channels ? previous[x - channels] : 0;
      let predicted = 0;
      if (filter === 1) predicted = left;
      else if (filter === 2) predicted = up;
      else if (filter === 3) predicted = (left + up) >> 1;
      else if (filter === 4) {
        const estimate = left + up - corner;
        const [dl, du, dc] = [Math.abs(estimate - left), Math.abs(estimate - up), Math.abs(estimate - corner)];
        predicted = dl <= du && dl <= dc ? left : du <= dc ? up : corner;
      }
      line[x] = (line[x] + predicted) & 255;
    }
    for (let x = 0; x < header.width; x++) {
      const from = x * channels;
      const to = (y * header.width + x) * 4;
      pixels[to] = line[from];
      pixels[to + 1] = line[from + 1];
      pixels[to + 2] = line[from + 2];
      pixels[to + 3] = channels === 4 ? line[from + 3] : 255;
    }
    previous = line;
  }
  return { ...header, pixels };
}

function covered(x, y, size) {
  const radius = size * 0.225;
  const dx = Math.max(radius - x, x - (size - radius), 0);
  const dy = Math.max(radius - y, y - (size - radius), 0);
  return dx * dx + dy * dy <= radius * radius;
}

function masked(image) {
  const { width, height, pixels } = image;
  const grid = 8;
  for (let y = 0; y < height; y++) {
    for (let x = 0; x < width; x++) {
      let inside = 0;
      for (let sy = 0; sy < grid; sy++) {
        for (let sx = 0; sx < grid; sx++) {
          if (covered(x + (sx + 0.5) / grid, y + (sy + 0.5) / grid, width)) inside++;
        }
      }
      pixels[(y * width + x) * 4 + 3] = Math.round((inside / (grid * grid)) * 255);
    }
  }
  return image;
}

function chunk(kind, body) {
  const out = Buffer.alloc(12 + body.length);
  out.writeUInt32BE(body.length, 0);
  out.write(kind, 4, "latin1");
  body.copy(out, 8);
  out.writeUInt32BE(zlib.crc32(out.subarray(4, 8 + body.length)), 8 + body.length);
  return out;
}

function encode(image) {
  const { width, height, pixels } = image;
  const header = Buffer.alloc(13);
  header.writeUInt32BE(width, 0);
  header.writeUInt32BE(height, 4);
  header[8] = 8;
  header[9] = 6;
  const raw = Buffer.alloc((width * 4 + 1) * height);
  for (let y = 0; y < height; y++) {
    pixels.copy(raw, y * (width * 4 + 1) + 1, y * width * 4, (y + 1) * width * 4);
  }
  const signature = Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]);
  return Buffer.concat([signature, chunk("IHDR", header), chunk("IDAT", zlib.deflateSync(raw, { level: 9 })), chunk("IEND", Buffer.alloc(0))]);
}

function bitmap(image) {
  const { width, height, pixels } = image;
  const maskStride = Math.ceil(width / 32) * 4;
  const out = Buffer.alloc(40 + width * height * 4 + maskStride * height);
  out.writeUInt32LE(40, 0);
  out.writeInt32LE(width, 4);
  out.writeInt32LE(height * 2, 8);
  out.writeUInt16LE(1, 12);
  out.writeUInt16LE(32, 14);
  out.writeUInt32LE(width * height * 4 + maskStride * height, 20);
  for (let y = 0; y < height; y++) {
    for (let x = 0; x < width; x++) {
      const from = ((height - 1 - y) * width + x) * 4;
      const to = 40 + (y * width + x) * 4;
      out[to] = pixels[from + 2];
      out[to + 1] = pixels[from + 1];
      out[to + 2] = pixels[from];
      out[to + 3] = pixels[from + 3];
    }
  }
  return out;
}

const entries = [
  ...bitmapSizes.map((size) => ({ size, body: bitmap(masked(decode(path.join(sourceDir, `${size}.png`)))) })),
  ...pngSizes.map((size) => ({ size, body: encode(masked(decode(path.join(sourceDir, `${size}.png`)))) })),
];
const directory = Buffer.alloc(6 + entries.length * 16);
directory.writeUInt16LE(1, 2);
directory.writeUInt16LE(entries.length, 4);
let offset = directory.length;
entries.forEach((entry, index) => {
  const at = 6 + index * 16;
  directory[at] = entry.size % 256;
  directory[at + 1] = entry.size % 256;
  directory.writeUInt16LE(1, at + 4);
  directory.writeUInt16LE(32, at + 6);
  directory.writeUInt32LE(entry.body.length, at + 8);
  directory.writeUInt32LE(offset, at + 12);
  offset += entry.body.length;
});
fs.writeFileSync(target, Buffer.concat([directory, ...entries.map((entry) => entry.body)]));
fs.writeFileSync(path.join(sourceDir, "masked.png"), entries[entries.length - 1].body);
console.log(`${target}: ${entries.length} images, ${offset} bytes`);
