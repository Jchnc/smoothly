// The film of the README. First: smoothly --film <folder> 1 24 en
// Then: node film.js <folder> ../../docs/smoothly.gif
import { readFileSync, readdirSync } from 'node:fs';
import sharp from 'sharp';

const [folder, out] = process.argv.slice(2);
const DELAY = 50; // as FRAME in stage.rs
const FADE = 5; // pictures

const files = readdirSync(folder).filter(f => /^\d+\.png$/.test(f)).sort();
const titles = readFileSync(`${folder}/titles.txt`, 'utf8').trim().split('\n').map(l => l.split('\t')).map(([at, text]) => ({ at: +at, text }));
const { width, height } = await sharp(`${folder}/${files[0]}`).metadata();

const written = (text, light) => Buffer.from(`<svg xmlns="http://www.w3.org/2000/svg" width="${width}" height="150">
  <g text-anchor="middle" font-family="Segoe UI" font-weight="600" font-size="38" opacity="${light}">
    <text x="${width / 2}" y="114" fill="#0b2028" opacity=".35">${text}</text>
    <text x="${width / 2}" y="112" fill="#fff">${text}</text>
  </g></svg>`);

const frames = await Promise.all(files.map((f, i) => {
  const n = titles.findLastIndex(t => t.at <= i);
  const end = titles[n + 1]?.at ?? files.length;
  // The very first picture is what is seen where nothing moves, so it has its title at once.
  const light = Math.min(1, n ? (i - titles[n].at + 1) / FADE : 1, (end - i) / FADE);
  return sharp(`${folder}/${f}`).removeAlpha().composite([{ input: written(titles[n].text, light), top: 0, left: 0 }]).raw().toBuffer();
}));
const { size } = await sharp(Buffer.concat(frames), { raw: { width, height: height * frames.length, channels: 3, pageHeight: height }, limitInputPixels: false })
  .gif({ effort: 6, dither: 0.6, interFrameMaxError: 1, loop: 0, delay: frames.map(() => DELAY) })
  .toFile(out);
console.log(`${frames.length} pictures, ${(size / 1e6).toFixed(1)} MB`);
