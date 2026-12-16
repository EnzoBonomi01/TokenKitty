// Writes the taskbar app icons used by the Remotion scene into public/taskbar/.
// Brand glyphs come from simple-icons (CC0) and @lobehub/icons-static-svg (MIT);
// the Windows shell glyphs are drawn here.
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const modules = new URL("../node_modules/", import.meta.url).pathname;
const lobeDir = join(modules, "@lobehub/icons-static-svg/icons");
const simpleDir = join(modules, "simple-icons/icons");
const out = new URL("../public/taskbar/", import.meta.url).pathname;
mkdirSync(out, { recursive: true });

const svg = (body, vb = "0 0 24 24") =>
  `<svg xmlns="http://www.w3.org/2000/svg" viewBox="${vb}">${body}</svg>`;
const inner = (file) => readFileSync(file, "utf8").replace(/^[\s\S]*?<svg[^>]*>/, "").replace(/<\/svg>\s*$/, "").replace(/<title>[^<]*<\/title>/, "");
// Monochrome glyph, optionally on a rounded tile.
const glyph = (file, color, tile, pad = 4) => {
  const g = inner(file);
  if (!tile) return svg(`<g fill="${color}">${g}</g>`);
  const s = 24 - pad * 2;
  return svg(
    `<rect width="24" height="24" rx="5.5" fill="${tile}"/>` +
      `<g fill="${color}" transform="translate(${pad} ${pad}) scale(${s / 24})">${g}</g>`,
  );
};
const lobe = (n) => join(lobeDir, `${n}.svg`);
const simple = (n) => join(simpleDir, `${n}.svg`);

// Chrome: three sectors whose edges are tangent to the inner circle, a white ring and a blue center.
const chrome = () => {
  const r = 4.6, R = 11, c = 12, k = Math.sqrt(R * R - r * r);
  const rad = (a) => (a * Math.PI) / 180;
  const edge = (phi) => {
    const p = [c + r * Math.cos(rad(phi)), c + r * Math.sin(rad(phi))];
    const d = rad(phi + 90);
    return { p, q: [p[0] + k * Math.cos(d), p[1] + k * Math.sin(d)] };
  };
  const f = (n) => n.toFixed(3);
  const sector = (a, b, color) => {
    const e1 = edge(a), e2 = edge(b);
    return `<path fill="${color}" d="M${f(c)} ${f(c)} L${f(e1.p[0])} ${f(e1.p[1])} L${f(e1.q[0])} ${f(e1.q[1])} A${R} ${R} 0 0 1 ${f(e2.q[0])} ${f(e2.q[1])} L${f(e2.p[0])} ${f(e2.p[1])} Z"/>`;
  };
  return svg(
    sector(270, 30, "#FBBC04") + sector(30, 150, "#34A853") + sector(150, 270, "#EA4335") +
      `<circle cx="12" cy="12" r="5.4" fill="#fff"/><circle cx="12" cy="12" r="4.3" fill="#1A73E8"/>`,
  );
};

const icons = {
  start: svg(
    `<defs><linearGradient id="w" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#5fd0ff"/><stop offset="1" stop-color="#0a78d6"/></linearGradient></defs>` +
      `<g fill="url(#w)"><rect x="2" y="2" width="9.5" height="9.5" rx="1"/><rect x="12.5" y="2" width="9.5" height="9.5" rx="1"/>` +
      `<rect x="2" y="12.5" width="9.5" height="9.5" rx="1"/><rect x="12.5" y="12.5" width="9.5" height="9.5" rx="1"/></g>`,
  ),
  search: svg(`<circle cx="10" cy="10" r="6.2" fill="none" stroke="#f2f2f2" stroke-width="2.2"/><path d="M14.6 14.6 L20.5 20.5" stroke="#f2f2f2" stroke-width="2.6" stroke-linecap="round"/>`),
  taskview: svg(`<rect x="7" y="3" width="14" height="12" rx="2" fill="#7d838f"/><rect x="3" y="8" width="14" height="12" rx="2" fill="#e9e9e9"/>`),
  explorer: svg(
    `<path d="M2 6.5A2 2 0 0 1 4 4.5h5l2 2h9a2 2 0 0 1 2 2V18a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2Z" fill="#e8a51c"/>` +
      `<path d="M2 9.5h20V18a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2Z" fill="#ffcb3d"/><rect x="9" y="12" width="6" height="2" rx="1" fill="#0b6fc6"/>`,
  ),
  spotify: glyph(simple("spotify"), "#1ED760"),
  obs: svg(`<circle cx="12" cy="12" r="11.5" fill="#24262b"/>`) .replace("</svg>", `<g fill="#f0f0f0" transform="translate(3 3) scale(0.75)">${inner(simple("obsstudio"))}</g></svg>`),
  chrome: chrome(),
  figma: readFileSync(lobe("figma-color"), "utf8"),
  claude: glyph(lobe("claude"), "#ffffff", "#D97757", 4),
  github: glyph(lobe("github"), "#111", "#ffffff", 3.5),
  chatgpt: glyph(lobe("openai"), "#f2f2f2"),
  antigravity: readFileSync(lobe("antigravity-color"), "utf8"),
  terminal: svg(`<rect x="1.5" y="3" width="21" height="18" rx="3" fill="#2b2d33" stroke="#5a5f6b" stroke-width="1"/><path d="M6 9 L9.5 12 L6 15" fill="none" stroke="#f2f2f2" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/><path d="M11.5 15.5h6" stroke="#f2f2f2" stroke-width="1.8" stroke-linecap="round"/>`),
  docker: svg(`<circle cx="12" cy="12" r="11.5" fill="#1D63ED"/>`).replace("</svg>", `<g fill="#fff" transform="translate(4 4) scale(0.667)">${inner(simple("docker"))}</g></svg>`),
};

for (const [name, text] of Object.entries(icons)) {
  // Drop the 1em sizing so the <img> box decides the size.
  writeFileSync(join(out, `${name}.svg`), text.replace(/ (width|height)="1em"/g, ""));
}
// White GitHub mark for the HyperFrames header.
writeFileSync(new URL("../hyperframes/assets/github.svg", import.meta.url).pathname, glyph(lobe("github"), "#f1efe9"));
console.log(`wrote ${Object.keys(icons).length} icons to ${out}`);
