// Writes src/tokens.css from design/tokens.json, the copy of the Kancil design system's
// tokens. One custom property per token; a token whose value differs in the dark theme is
// set again under the dark colour scheme. An alias such as "{navy}" becomes var(--navy).
import { readFileSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

type Value = string | Record<string, string>;
interface Token {
  name: string;
  value: Value;
}
interface Tokens {
  name: string;
  color: { themes: { id: string }[]; tokens: Token[] };
  type: { families: Record<string, string> };
  [family: string]: unknown;
}

const here = dirname(fileURLToPath(import.meta.url));
const tokens = JSON.parse(readFileSync(join(here, '../design/tokens.json'), 'utf8')) as Tokens;
const [primary = 'light', ...others] = tokens.color.themes.map((theme) => theme.id);

const css = (value: string) => value.replace(/^\{([A-Za-z0-9_.-]+)\}$/, 'var(--$1)');
const inTheme = (value: Value, theme: string) => (typeof value === 'string' ? value : (value[theme] ?? value[primary]!));

const families = Object.entries(tokens)
  .filter((entry): entry is [string, { tokens: Token[] }] => entry[0] !== 'type' && Array.isArray((entry[1] as { tokens?: unknown } | null)?.tokens))
  .map(([name, family]) => ({ name, tokens: family.tokens }));

const base: string[] = [];
for (const [name, stack] of Object.entries(tokens.type.families)) base.push(`  --font-${name}: ${stack};`);
for (const family of families) {
  base.push(`  /* ${family.name} */`);
  for (const token of family.tokens) base.push(`  --${token.name}: ${css(inTheme(token.value, primary))};`);
}

const themed = (theme: string) =>
  families.flatMap((family) => family.tokens.filter((token) => typeof token.value !== 'string' && token.value[theme] !== undefined && token.value[theme] !== token.value[primary]).map((token) => `    --${token.name}: ${css(inTheme(token.value, theme))};`));

const out = [`/* ${tokens.name} — generated from design/tokens.json by scripts/sync-tokens.ts. Do not edit. */`, ':root {', ...base, '}', ''];
for (const theme of others) {
  // The app follows the system setting, so the second theme applies under that colour scheme.
  out.push(`@media (prefers-color-scheme: ${theme}) {`, '  :root {', ...themed(theme), '  }', '}', '');
}
writeFileSync(join(here, '../src/tokens.css'), out.join('\n'));
console.log(`wrote src/tokens.css: ${families.reduce((count, family) => count + family.tokens.length, 0)} tokens, ${1 + others.length} themes`);
