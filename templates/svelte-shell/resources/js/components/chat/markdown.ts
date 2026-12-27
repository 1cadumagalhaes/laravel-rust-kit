/**
 * XSS-safe, linear-time Markdown parser for chat messages.
 *
 * Produces structured AST nodes for Svelte template rendering without raw HTML.
 */

export type MarkdownInline =
  | { type: 'text'; text: string }
  | { type: 'bold'; text: string }
  | { type: 'code'; text: string }
  | { type: 'break' };

export type MarkdownBlock =
  | { type: 'paragraph'; inlines: MarkdownInline[] }
  | { type: 'heading'; level: 1 | 2 | 3; inlines: MarkdownInline[] }
  | { type: 'code'; language: string; content: string }
  | { type: 'unordered-list'; items: MarkdownInline[][] }
  | { type: 'ordered-list'; start: number; items: MarkdownInline[][] };

const CONTROL_CHAR_REGEX = /[\u0000-\u001f\u007f]/;

function stripLeadingUpToThreeSpaces(line: string): string {
  let spaces = 0;
  while (spaces < 3 && spaces < line.length && line[spaces] === ' ') {
    spaces += 1;
  }
  return line.slice(spaces);
}

function parseFenceOpen(line: string): string | null {
  const trimmed = stripLeadingUpToThreeSpaces(line);
  if (!trimmed.startsWith('```')) {
    return null;
  }
  return trimmed.slice(3).trim();
}

function isFenceClose(line: string): boolean {
  const trimmed = stripLeadingUpToThreeSpaces(line);
  if (!trimmed.startsWith('```')) {
    return false;
  }
  return trimmed.slice(3).trim() === '';
}

function parseHeading(line: string): { level: 1 | 2 | 3; text: string } | null {
  const trimmed = stripLeadingUpToThreeSpaces(line);
  if (trimmed.startsWith('### ')) {
    return { level: 3, text: trimmed.slice(4) };
  }
  if (trimmed.startsWith('## ')) {
    return { level: 2, text: trimmed.slice(3) };
  }
  if (trimmed.startsWith('# ')) {
    return { level: 1, text: trimmed.slice(2) };
  }
  return null;
}

function parseUnorderedListItem(line: string): string | null {
  const trimmed = stripLeadingUpToThreeSpaces(line);
  if (trimmed.startsWith('- ') || trimmed.startsWith('* ')) {
    return trimmed.slice(2);
  }
  return null;
}

function parseOrderedListItem(line: string): { start: number; text: string } | null {
  const trimmed = stripLeadingUpToThreeSpaces(line);
  let index = 0;
  while (index < trimmed.length) {
    const code = trimmed.charCodeAt(index);
    if (code >= 48 && code <= 57) {
      index += 1;
    } else {
      break;
    }
  }
  if (index === 0 || index + 1 >= trimmed.length) {
    return null;
  }
  if (trimmed[index] !== '.' || trimmed[index + 1] !== ' ') {
    return null;
  }
  const parsed = Number.parseInt(trimmed.slice(0, index), 10);
  if (!Number.isSafeInteger(parsed) || parsed < 0) {
    return null;
  }
  return { start: parsed, text: trimmed.slice(index + 2) };
}

function pushText(target: MarkdownInline[], chunk: string): void {
  if (chunk === '') {
    return;
  }
  const last = target[target.length - 1];
  if (last && last.type === 'text') {
    last.text += chunk;
  } else {
    target.push({ type: 'text', text: chunk });
  }
}

/**
 * Parse inline `**bold**` and `` `code` `` spans in O(n) worst-case time.
 * Code spans stay literal and unclosed markers fall back to plain text.
 */
function parseInlines(input: string): MarkdownInline[] {
  const result: MarkdownInline[] = [];
  let cursor = 0;
  let noMoreBacktick = false;
  let noMoreBold = false;
  const len = input.length;

  while (cursor < len) {
    const ch = input[cursor];

    if (ch === '`' && !noMoreBacktick) {
      const close = input.indexOf('`', cursor + 1);
      if (close !== -1) {
        result.push({ type: 'code', text: input.slice(cursor + 1, close) });
        cursor = close + 1;
        continue;
      }
      noMoreBacktick = true;
      pushText(result, '`');
      cursor += 1;
      continue;
    }

    if (ch === '*' && input[cursor + 1] === '*' && !noMoreBold) {
      const close = input.indexOf('**', cursor + 2);
      if (close !== -1) {
        const inner = input.slice(cursor + 2, close);
        if (inner.length > 0) {
          result.push({ type: 'bold', text: inner });
          cursor = close + 2;
          continue;
        }
        pushText(result, '****');
        cursor = close + 2;
        continue;
      }
      noMoreBold = true;
      pushText(result, '**');
      cursor += 2;
      continue;
    }

    let next = cursor + 1;
    while (next < len) {
      const nextCh = input[next];
      if ((nextCh === '`' && !noMoreBacktick) || (nextCh === '*' && input[next + 1] === '*' && !noMoreBold)) {
        break;
      }
      next += 1;
    }

    pushText(result, input.slice(cursor, next));
    cursor = next;
  }

  return result;
}

/**
 * Parse a safe subset of Markdown into structured blocks.
 * Never throws and supports unclosed code fences during live streaming.
 */
export function parseMarkdown(input: string): MarkdownBlock[] {
  if (typeof input !== 'string' || input === '') {
    return [];
  }

  const normalized = input.replace(/\r\n/g, '\n').replace(/\r/g, '\n');
  const lines = normalized.split('\n');
  const blocks: MarkdownBlock[] = [];

  let paragraphLines: string[] = [];
  let unorderedItems: MarkdownInline[][] = [];
  let orderedItems: MarkdownInline[][] = [];
  let orderedStart = 1;

  function flushParagraph(): void {
    if (paragraphLines.length === 0) {
      return;
    }
    const inlines: MarkdownInline[] = [];
    for (let i = 0; i < paragraphLines.length; i += 1) {
      if (i > 0) {
        inlines.push({ type: 'break' });
      }
      const line = paragraphLines[i];
      if (line !== undefined) {
        inlines.push(...parseInlines(line));
      }
    }
    blocks.push({ type: 'paragraph', inlines });
    paragraphLines = [];
  }

  function flushUnorderedList(): void {
    if (unorderedItems.length === 0) {
      return;
    }
    blocks.push({ type: 'unordered-list', items: unorderedItems });
    unorderedItems = [];
  }

  function flushOrderedList(): void {
    if (orderedItems.length === 0) {
      return;
    }
    blocks.push({ type: 'ordered-list', start: orderedStart, items: orderedItems });
    orderedItems = [];
    orderedStart = 1;
  }

  function flushAll(): void {
    flushParagraph();
    flushUnorderedList();
    flushOrderedList();
  }

  let index = 0;
  while (index < lines.length) {
    const line = lines[index] ?? '';

    const fenceLanguage = parseFenceOpen(line);
    if (fenceLanguage !== null) {
      flushAll();
      const codeLines: string[] = [];
      index += 1;
      while (index < lines.length) {
        const codeLine = lines[index] ?? '';
        if (isFenceClose(codeLine)) {
          index += 1;
          break;
        }
        codeLines.push(codeLine);
        index += 1;
      }
      blocks.push({
        type: 'code',
        language: fenceLanguage,
        content: codeLines.join('\n'),
      });
      continue;
    }

    if (line.trim() === '') {
      flushAll();
      index += 1;
      continue;
    }

    const heading = parseHeading(line);
    if (heading !== null) {
      flushAll();
      blocks.push({
        type: 'heading',
        level: heading.level,
        inlines: parseInlines(heading.text),
      });
      index += 1;
      continue;
    }

    const unorderedText = parseUnorderedListItem(line);
    if (unorderedText !== null) {
      flushParagraph();
      flushOrderedList();
      unorderedItems.push(parseInlines(unorderedText));
      index += 1;
      continue;
    }

    const orderedItem = parseOrderedListItem(line);
    if (orderedItem !== null) {
      flushParagraph();
      flushUnorderedList();
      if (orderedItems.length === 0) {
        orderedStart = orderedItem.start;
      }
      orderedItems.push(parseInlines(orderedItem.text));
      index += 1;
      continue;
    }

    flushUnorderedList();
    flushOrderedList();
    paragraphLines.push(line);
    index += 1;
  }

  flushAll();
  return blocks;
}

/**
 * Flatten Markdown down to a single-line plain-text preview.
 *
 * Single linear pass, no backtracking regexes. Never throws.
 */
export function stripMarkdownPreview(input: string): string {
  if (typeof input !== 'string' || input === '') {
    return '';
  }

  const len = input.length;
  const parts: string[] = [];
  let index = 0;

  const lastPart = (): string | undefined => parts[parts.length - 1];
  const atWordBoundary = (): boolean => parts.length === 0 || lastPart() === ' ';

  // Whitespace runs collapse to one space; leading/trailing space is trimmed at the end.
  const pushSpace = (): void => {
    if (parts.length > 0 && lastPart() !== ' ') {
      parts.push(' ');
    }
  };

  const isBreakChar = (code: number): boolean =>
    code === 32 || // space
    code === 9 || // tab
    code === 10 || // \n
    code === 13 || // \r
    code === 12 || // \f
    code === 11 || // \v
    code === 0xa0; // non-breaking space

  const isAsciiAlnum = (ch: string | undefined): boolean => {
    if (ch === undefined) {
      return false;
    }
    const code = ch.charCodeAt(0);
    return (
      (code >= 48 && code <= 57) || (code >= 65 && code <= 90) || (code >= 97 && code <= 122)
    );
  };

  while (index < len) {
    const ch = input[index] as string;
    const code = input.charCodeAt(index);

    if (isBreakChar(code)) {
      pushSpace();
      index += 1;
      continue;
    }

    // Backslash escapes markdown punctuation: emit the escaped char literally.
    if (ch === '\\' && index + 1 < len) {
      const next = input[index + 1] as string;
      const escapable =
        next === '*' ||
        next === '_' ||
        next === '`' ||
        next === '#' ||
        next === '[' ||
        next === ']' ||
        next === '<' ||
        next === '>' ||
        next === '\\';
      if (escapable) {
        parts.push(next);
        index += 2;
        continue;
      }
    }

    // ATX heading marker at start of text or after whitespace: `# ` .. `###### `.
    if (ch === '#' && atWordBoundary()) {
      let hashes = 0;
      while (hashes < 6 && index + hashes < len && input[index + hashes] === '#') {
        hashes += 1;
      }
      const afterHashes = input[index + hashes];
      if (hashes > 0 && afterHashes !== undefined && isBreakChar(afterHashes.charCodeAt(0))) {
        index += hashes;
        continue;
      }
    }

    // Unordered list prefixes `- `, `* `, `+ `, `• ` at start or after whitespace.
    if (
      (ch === '-' || ch === '*' || ch === '+' || ch === '\u2022') &&
      atWordBoundary()
    ) {
      const afterMarker = input[index + 1];
      if (afterMarker !== undefined && isBreakChar(afterMarker.charCodeAt(0))) {
        index += 1;
        continue;
      }
    }

    // Code fences and inline code markers carry no preview value.
    if (ch === '`') {
      index += 1;
      continue;
    }

    // Strong emphasis: `**` and `__`.
    if ((ch === '*' || ch === '_') && input[index + 1] === ch) {
      index += 2;
      while (index < len && input[index] === ch) {
        index += 1;
      }
      continue;
    }

    // Single `*` emphasis marker: always dropped.
    if (ch === '*') {
      index += 1;
      continue;
    }

    // `_` emphasis marker: keep intra-word underscores such as `account_id` / `SUP_123`.
    if (ch === '_') {
      const before = index > 0 ? input[index - 1] : undefined;
      const next = input[index + 1];
      if (isAsciiAlnum(before) && isAsciiAlnum(next)) {
        parts.push('_');
      }
      index += 1;
      continue;
    }

    parts.push(ch);
    index += 1;
  }

  return parts.join('').trim();
}

/**
 * Validate and normalize an internal app-relative href.
 * Rejects protocol-relative URLs, external origins, backslashes, and control chars.
 */
export function isSafeInternalHref(raw: string | null | undefined): string | null {
  if (typeof raw !== 'string') {
    return null;
  }
  const trimmed = raw.trim();
  if (trimmed === '' || !trimmed.startsWith('/') || trimmed.startsWith('//')) {
    return null;
  }
  if (trimmed.includes('\\') || CONTROL_CHAR_REGEX.test(trimmed)) {
    return null;
  }
  try {
    const parsed = new URL(trimmed, 'http://localhost');
    if (parsed.origin !== 'http://localhost') {
      return null;
    }
    const normalized = `${parsed.pathname}${parsed.search}${parsed.hash}`;
    if (!normalized.startsWith('/') || normalized.startsWith('//')) {
      return null;
    }
    return normalized;
  } catch {
    return null;
  }
}
