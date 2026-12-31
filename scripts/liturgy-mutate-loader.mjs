import { readFileSync } from 'node:fs';

export async function load(url, context, nextLoad) {
  const target = process.env.LITURGY_MUTATE_TARGET_URL;
  const sourceFile = process.env.LITURGY_MUTATE_SOURCE_FILE;
  if (target && sourceFile && url === target) {
    return {
      format: 'module',
      shortCircuit: true,
      source: readFileSync(sourceFile, 'utf8'),
    };
  }
  return nextLoad(url, context);
}
