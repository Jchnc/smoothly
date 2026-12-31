// The pictures of the README. First, from the root of the project, with an empty folder of your own as <in>:
//   smoothly --render <in>\base 2 24 en
//   smoothly --render <in>\left 2 24 en left spread      (and top center, right center)
//   smoothly --render <in>\cyan 2 0 en bottom center #22d3ee
//   smoothly --render <in>\pink 2 16 en bottom center #f472b6
// Then: node stills.js <in> ../../docs
import sharp from 'sharp';

const [from, to] = process.argv.slice(2);
const SCALE = 2;
// Four whole screens fit in it.
const [WIDE, TALL] = [1200, 728];

/** A piece of a picture, in units of the design, as large as asked for. */
const piece = async (name, [x, y, w, h], width, height) =>
  sharp(`${from}/${name}.png`).removeAlpha()
    .extract({ left: Math.round(x * SCALE), top: Math.round(y * SCALE), width: Math.round(w * SCALE), height: Math.round(h * SCALE) })
    .resize(width, height).png().toBuffer();
const save = (image, name) => image.webp({ quality: 90, effort: 6 }).toFile(`${to}/${name}.webp`).then(r => console.log(name, Math.round(r.size / 1024), 'KB'));
/** Several side by side or in rows, with a thin gap that shows the page. */
const board = async (name, pieces, gap = 12) => {
  const all = await Promise.all(pieces.map(async p => ({ input: await piece(p.name, p.at, p.w, p.h), left: p.x, top: p.y })));
  const right = Math.max(...pieces.map(p => p.x + p.w)), bottom = Math.max(...pieces.map(p => p.y + p.h));
  await save(sharp({ create: { width: right, height: bottom, channels: 4, background: '#0000' } }).composite(all), name);
};
/** The lower end of the screen around `x`, as high as asked for. */
const low = (x, h) => { const w = h * WIDE / TALL; return [Math.min(Math.max(x - w / 2, 0), 1260 - w), 760 - h, w, h]; };
const single = (name, picture, x, h) => board(name, [{ name: picture, at: low(x, h), x: 0, y: 0, w: WIDE, h: TALL }]);


const half = (TALL - 12) / 2, side = (WIDE - 12) / 2, third = (WIDE - 24) / 3;
await Promise.all([
  // What sets it apart.
  single('lyrics', 'base/lyrics', 530, 530),
  single('ai', 'base/ai', 630, 600),
  single('notices', 'base/card', 530, 340),
  board('islands', ['base/rest', 'base/joined'].map((name, i) => ({ name, at: [340, 760 - 640 * half / WIDE, 640, 640 * half / WIDE], x: 0, y: i * (half + 12), w: WIDE, h: half }))),
  board('edges', ['left/performance', 'top/music', 'base/start', 'right/calendar']
    .map((name, i) => ({ name, at: [0, 0, 1260, 760], x: (i % 2) * (side + 12), y: (i >> 1) * (half + 12), w: side, h: half }))),
  board('looks', ['base/controls', 'cyan/controls', 'pink/controls']
    .map((name, i) => ({ name, at: [923 - 380 * third / TALL, 0, 760 * third / TALL, 760], x: i * (third + 12), y: 0, w: third, h: TALL }))),
  // And the rest.
  single('start', 'base/start', 390, 590),
  single('performance', 'base/performance', 640, 720),
  single('controls', 'base/controls-mixer', 923, 620),
  single('calendar', 'base/calendar', 840, 660),
  single('tools', 'base/tools', 530, 450),
  single('settings', 'base/settings', 860, 640),
]);
