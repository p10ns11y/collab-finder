import { readFileSync, writeFileSync } from 'node:fs';

type Tokens = {
  color: Record<string, string>;
  dark: Record<string, string>;
  space: Record<string, string>;
  radius: Record<string, string>;
  shadow: Record<string, string>;
  motion: Record<string, string>;
  type: { display: string; family: string; scale: Record<string, string> };
};
const kebab = (s: string) => s.replace(/[A-Z]/g, m => `-${m.toLowerCase()}`);
const t = JSON.parse(readFileSync(new URL('../src/tokens.json', import.meta.url), 'utf8')) as Tokens;
const lines: string[] = [];
for (const [k, v] of Object.entries(t.color)) lines.push(`  --color-${kebab(k)}: ${v};`);
for (const [k, v] of Object.entries(t.dark)) lines.push(`  --dark-${kebab(k)}: ${v};`);
lines.push(`  --font-display: ${t.type.display};`, `  --font-sans: ${t.type.family};`);
for (const [k, v] of Object.entries(t.radius)) lines.push(`  --radius-${k}: ${v};`);
for (const [k, v] of Object.entries(t.shadow)) lines.push(`  --shadow-${kebab(k)}: ${v};`);
for (const [k, v] of Object.entries(t.motion)) lines.push(`  --${kebab(k)}: ${v};`);
for (const [k, v] of Object.entries(t.type.scale)) lines.push(`  --text-${k}: ${v};`);
writeFileSync(new URL('../src/tokens.css', import.meta.url), `@theme {\n${lines.join('\n')}\n}\n`);
