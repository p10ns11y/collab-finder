import { createRequire } from 'node:module';
import { pathToFileURL } from 'node:url';

const webRequire = createRequire(new URL('../apps/web/package.json', import.meta.url));
const coreRequire = createRequire(new URL('../packages/core/package.json', import.meta.url));

export async function resolve(specifier, context, nextResolve) {
  if (specifier === 'xstate' || specifier.startsWith('xstate/')) {
    return nextResolve(pathToFileURL(webRequire.resolve(specifier)).href, context);
  }
  if (specifier === 'fast-check' || specifier.startsWith('fast-check/')) {
    return nextResolve(pathToFileURL(coreRequire.resolve(specifier)).href, context);
  }
  if (specifier === 'effect' || specifier.startsWith('effect/')) {
    return nextResolve(pathToFileURL(coreRequire.resolve(specifier)).href, context);
  }
  return nextResolve(specifier, context);
}
