import { readdirSync, readFileSync, statSync } from 'node:fs';
import { join, relative } from 'node:path';
import { fileURLToPath } from 'node:url';
import ts from 'typescript';

export const BANNED_COPY_PHRASES = [
  'Scoring details',
  'Shown score',
  'needsCheck',
  'Pack approved (v0)',
  'Matched in',
  'Compare with career-ops',
  'collab-finder',
  'MCP',
  'connector',
  'not connected',
  'no source connected',
  'Open source',
  'not checked',
  'fixture',
  'debug',
  'TODO',
  'v0',
] as const;

export type BannedCopyPhrase = (typeof BANNED_COPY_PHRASES)[number];

export type CopyAllowEntry = {
  phrase: BannedCopyPhrase;
  where: ReadonlyArray<string>;
  reason: string;
};

export type CopyFinding = {
  where: string;
  phrase: BannedCopyPhrase;
  snippet: string;
  line?: number;
};

const escapeRegExp = (s: string): string => s.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');

const phraseRegex = (phrase: string): RegExp => {
  const start = /^\w/.test(phrase) ? '(?<![A-Za-z0-9_])' : '';
  const end = /\w$/.test(phrase) ? '(?![A-Za-z0-9_])' : '';
  return new RegExp(`${start}${escapeRegExp(phrase)}${end}`, 'i');
};

const COMPILED: ReadonlyArray<{ phrase: BannedCopyPhrase; pattern: RegExp }> =
  BANNED_COPY_PHRASES.map(phrase => ({ phrase, pattern: phraseRegex(phrase) }));

export function findBannedPhrases(text: string): ReadonlyArray<BannedCopyPhrase> {
  if (!text.trim()) return [];
  const hits: BannedCopyPhrase[] = [];
  for (const entry of COMPILED) {
    if (entry.pattern.test(text)) hits.push(entry.phrase);
  }
  return hits;
}

export function loadCopyAllowlist(
  allowlistPath: string = fileURLToPath(new URL('./copy-allowlist.json', import.meta.url)),
): ReadonlyArray<CopyAllowEntry> {
  return JSON.parse(readFileSync(allowlistPath, 'utf8')) as ReadonlyArray<CopyAllowEntry>;
}

export function isAllowlisted(
  where: string,
  phrase: BannedCopyPhrase,
  allowlist: ReadonlyArray<CopyAllowEntry>,
): boolean {
  return allowlist.some(entry => entry.phrase === phrase && entry.where.includes(where));
}

export function findUnallowlistedInText(
  where: string,
  text: string,
  allowlist: ReadonlyArray<CopyAllowEntry> = loadCopyAllowlist(),
): ReadonlyArray<CopyFinding> {
  const hits = findBannedPhrases(text);
  const snippet = text.replace(/\s+/g, ' ').trim().slice(0, 140);
  return hits
    .filter(phrase => !isAllowlisted(where, phrase, allowlist))
    .map(phrase => ({ where, phrase, snippet }));
}

const VISIBLE_JSX_ATTRS = new Set(['aria-label', 'title', 'placeholder', 'alt']);

const NON_COPY_PROP_KEYS = new Set([
  'id',
  'kind',
  'type',
  'transport',
  'writes',
  'outcome',
  'recordedBy',
  'schema',
  'version',
  'source',
  'href',
  'url',
  'actionUrl',
  'publicProfileUrl',
  'flagCode',
  'capabilities',
  'destinationKinds',
  'reads',
  'asOf',
  'postedAt',
  'checkedAt',
  'updatedAt',
  'download',
  'event',
  'target',
  'key',
  'role',
  'className',
]);

const INTERNAL_CALLS = new Set([
  'querySelector',
  'querySelectorAll',
  'getAttribute',
  'getElementById',
  'createElement',
  'addEventListener',
  'removeEventListener',
  'matchMedia',
  'getItem',
  'setItem',
  'removeItem',
  'upsertTracked',
  'send',
  'includes',
  'startsWith',
  'endsWith',
  'indexOf',
  'split',
  'match',
  'test',
  'has',
  'get',
]);

const COMPARISON_OPS = new Set([
  ts.SyntaxKind.EqualsEqualsEqualsToken,
  ts.SyntaxKind.ExclamationEqualsEqualsToken,
  ts.SyntaxKind.EqualsEqualsToken,
  ts.SyntaxKind.ExclamationEqualsToken,
]);

const URL_OR_PATH = /^(?:https?:\/\/|\/[a-z0-9._?=&/#-]*$)/i;

type ExtractedChunk = {
  text: string;
  line: number;
  strictVisible: boolean;
};

const isDocumentTitleAssign = (node: ts.Node): boolean => {
  if (!ts.isBinaryExpression(node) || node.operatorToken.kind !== ts.SyntaxKind.EqualsToken) return false;
  if (!ts.isPropertyAccessExpression(node.left)) return false;
  return node.left.name.text === 'title' && node.left.expression.getText() === 'document';
};

const calleeName = (expr: ts.LeftHandSideExpression): string | null => {
  if (ts.isIdentifier(expr)) return expr.text;
  if (ts.isPropertyAccessExpression(expr)) return expr.name.text;
  return null;
};

const propKeyName = (name: ts.PropertyName): string | null => {
  if (ts.isIdentifier(name) || ts.isStringLiteral(name) || ts.isNoSubstitutionTemplateLiteral(name)) return name.text;
  return null;
};

export function extractVisibleSourceStrings(filePath: string, sourceText: string): ReadonlyArray<ExtractedChunk> {
  const kind = filePath.endsWith('.tsx') ? ts.ScriptKind.TSX : ts.ScriptKind.TS;
  const sf = ts.createSourceFile(filePath, sourceText, ts.ScriptTarget.Latest, true, kind);
  const out: ExtractedChunk[] = [];

  const push = (node: ts.Node, text: string, strictVisible: boolean) => {
    const trimmed = text.trim();
    if (!trimmed) return;
    if (!strictVisible && URL_OR_PATH.test(trimmed)) return;
    const { line } = sf.getLineAndCharacterOfPosition(node.getStart(sf));
    out.push({ text: trimmed, line: line + 1, strictVisible });
  };

  const visit = (node: ts.Node, inVisibleContext: boolean) => {
    if (ts.isImportDeclaration(node) || ts.isExportDeclaration(node)) return;
    if (ts.isTypeNode(node) || ts.isInterfaceDeclaration(node) || ts.isTypeAliasDeclaration(node)) return;

    if (ts.isJsxText(node)) {
      push(node, node.getText(sf), true);
      return;
    }

    if (ts.isJsxAttribute(node)) {
      const attrName = node.name.getText(sf);
      if (!VISIBLE_JSX_ATTRS.has(attrName) || !node.initializer) return;
      visit(node.initializer, true);
      return;
    }

    if (isDocumentTitleAssign(node)) {
      visit((node as ts.BinaryExpression).right, true);
      return;
    }

    if (ts.isBinaryExpression(node) && COMPARISON_OPS.has(node.operatorToken.kind)) {
      return;
    }

    if (ts.isCaseClause(node)) {
      for (const st of node.statements) visit(st, inVisibleContext);
      return;
    }

    if (ts.isPropertyAssignment(node)) {
      const key = propKeyName(node.name);
      if (key && (NON_COPY_PROP_KEYS.has(key) || /^[A-Z][A-Z0-9_]+$/.test(key))) return;
      visit(node.initializer, inVisibleContext);
      return;
    }

    if (ts.isCallExpression(node)) {
      const name = calleeName(node.expression);
      if (name && INTERNAL_CALLS.has(name)) return;
      if (node.expression.kind === ts.SyntaxKind.ImportKeyword) return;
      if (name === 'setAttribute' && node.arguments.length >= 2) {
        const first = node.arguments[0];
        if (first && ts.isStringLiteral(first) && VISIBLE_JSX_ATTRS.has(first.text)) {
          visit(node.arguments[1]!, true);
        }
        return;
      }
      for (const arg of node.arguments) visit(arg, inVisibleContext);
      return;
    }

    if (ts.isJsxExpression(node)) {
      if (node.expression) visit(node.expression, true);
      return;
    }

    if (ts.isStringLiteral(node) || ts.isNoSubstitutionTemplateLiteral(node)) {
      push(node, node.text, inVisibleContext);
      return;
    }

    if (ts.isTemplateHead(node) || ts.isTemplateMiddle(node) || ts.isTemplateTail(node)) {
      push(node, node.text, inVisibleContext);
      return;
    }

    ts.forEachChild(node, child => visit(child, inVisibleContext));
  };

  visit(sf, false);
  return out;
}

const walkSource = (dir: string, out: string[] = []): string[] => {
  for (const name of readdirSync(dir)) {
    const full = join(dir, name);
    if (statSync(full).isDirectory()) walkSource(full, out);
    else if (/\.(?:ts|tsx)$/.test(name) && !name.endsWith('.d.ts')) out.push(full);
  }
  return out.sort();
};

export function scanSourceDirectory(
  srcDir: string = fileURLToPath(new URL('../src', import.meta.url)),
  repoRoot: string = fileURLToPath(new URL('../../..', import.meta.url)),
  allowlist: ReadonlyArray<CopyAllowEntry> = loadCopyAllowlist(),
): ReadonlyArray<CopyFinding> {
  const findings: CopyFinding[] = [];
  for (const file of walkSource(srcDir)) {
    const rel = relative(repoRoot, file).replace(/\\/g, '/');
    const sourceText = readFileSync(file, 'utf8');
    for (const chunk of extractVisibleSourceStrings(file, sourceText)) {
      for (const phrase of findBannedPhrases(chunk.text)) {
        if (!isAllowlisted(rel, phrase, allowlist)) {
          findings.push({
            where: rel,
            phrase,
            snippet: chunk.text.replace(/\s+/g, ' ').slice(0, 140),
            line: chunk.line,
          });
        }
      }
    }
  }
  return findings;
}
