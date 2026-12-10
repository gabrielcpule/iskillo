// A small POSIX-shell reader for the agent guard (guard.mjs).
//
// It splits a Bash command line into simple commands the way a shell would,
// so the guard can tell a program being run from the same word inside a
// quoted argument, a comment or a here-document. It understands:
//
// - quotes ('…', "…", $'…'), backslash escapes and line continuations;
// - the separators ; & && | || |& and newlines, and ( … ) subshells;
// - commands inside $( … ), backticks and <( … ) / >( … ), which it reads
//   as commands of their own (best effort);
// - redirections, whose targets are not arguments, and here-documents and
//   here-strings, whose text is kept as data on the command they belong to.
//
// It never runs or expands anything. A word that holds an expansion ($VAR,
// $( … ), backticks) is marked `dynamic`; its `value` keeps that part as the
// source text, so the guard can still search a commit message built with
// "$(cat <<'EOF' … EOF)".

export class ShellSyntaxError extends Error {}

/**
 * @typedef {{ value: string, dynamic: boolean, plain: boolean }} Word
 *   `plain`: only unquoted, unescaped literal characters (reserved words).
 * @typedef {{ words: Word[], data: string[], pipeIn: Command | null, scope: number, parentScope: number | null }} Command
 *   `data` holds the text of the command's here-documents and here-strings;
 *   `pipeIn` is the command whose output is piped into this one; `scope` is
 *   the subshell it runs in (0 at the top level), `parentScope` that
 *   subshell's parent, so a `cd` in ( … ) can be kept inside it; `piped`
 *   is true when its output goes into a pipe (with `pipeIn`, it marks the
 *   parts of a pipeline, which also run in subshells of their own).
 */

/**
 * Splits `src` into simple commands, in the order they appear. Throws
 * ShellSyntaxError on text a shell would refuse (an unterminated quote or
 * substitution).
 * @param {string} src
 * @returns {Command[]}
 */
export function parse(src) {
  const parser = new Parser(src);
  const out = [];
  parser.list(out, null);
  return out;
}

const OPERATOR_CHARS = new Set([';', '&', '|', '(', ')', '<', '>', '\n']);

class Parser {
  constructor(src) {
    this.s = src;
    this.i = 0;
    /** @type {{ cmd: Command, delim: string, stripTabs: boolean }[]} */
    this.pending = [];
    this.cases = 0;
    this.casePattern = false;
    // Subshell scopes: ( … ), $( … ), backticks, <( … ). 0 is the top level.
    this.scopeCount = 0;
    this.currentScope = 0;
  }

  peek(n = 0) {
    return this.s[this.i + n];
  }

  /**
   * Reads commands into `out` until the end of input or, when `end` is ')',
   * until the matching close parenthesis (consumed).
   */
  list(out, end, scope = 0, parentScope = null) {
    const outerScope = this.currentScope;
    this.currentScope = scope;
    const fresh = () => newCommand(scope, parentScope);
    let cur = fresh();
    // The commands of a ( … ) or { …; } group just read, for a pipe after it.
    let group = null;
    const braces = [];
    const flush = (pipe = false) => {
      let from = null;
      if (cur.words.length || cur.data.length) {
        // A pipeline's parts each run in a subshell of their own.
        if (pipe) cur.piped = true;
        out.push(cur);
        const first = cur.words[0];
        // One entry per leading `{`, so nested groups close one by one.
        for (const w of cur.words) {
          if (!(w.plain && w.value === '{')) break;
          braces.push(out.length - 1);
        }
        if (first?.plain && first.value === '}' && braces.length) {
          group = out.slice(braces.pop());
        } else {
          group = null;
        }
        from = group ?? cur;
      } else if (group) {
        from = group;
      }
      cur = fresh();
      if (pipe && from) cur.pipeIn = Array.isArray(from) ? merged(from) : from;
      group = pipe ? null : group;
    };
    while (this.i < this.s.length) {
      const c = this.peek();
      if (c === ' ' || c === '\t' || c === '\r') {
        this.i++;
      } else if (c === '\\' && this.peek(1) === '\n') {
        this.i += 2;
      } else if (c === '\n') {
        this.i++;
        flush();
        group = null;
        this.hereDocBodies();
      } else if (c === '#') {
        while (this.i < this.s.length && this.peek() !== '\n') this.i++;
      } else if (this.casePattern && !cur.words.length && c !== ';') {
        this.readCasePattern(out);
      } else if (c === ')') {
        this.i++;
        if (end === ')') {
          flush();
          this.currentScope = outerScope;
          return;
        }
        // A stray ')': a separator.
        flush();
      } else if (c === '(') {
        this.i++;
        flush();
        const start = out.length;
        this.list(out, ')', ++this.scopeCount, scope);
        group = out.slice(start);
      } else if ((c === '<' || c === '>') && this.peek(1) === '(') {
        // Process substitution: a word whose commands run.
        this.i += 2;
        const start = this.i - 2;
        this.list(out, ')', ++this.scopeCount, scope);
        cur.words.push({ value: this.s.slice(start, this.i), dynamic: true, plain: false });
      } else if (c === '&' && this.peek(1) === '>') {
        this.i += this.peek(2) === '>' ? 3 : 2;
        this.redirectTarget(out);
      } else if (c === ';' || c === '&' || c === '|') {
        this.i++;
        const n = this.peek();
        let op = c;
        if ((c === '&' && n === '&') || (c === '|' && (n === '|' || n === '&')) || (c === ';' && (n === ';' || n === '&'))) {
          op += n;
          this.i++;
          if (op === ';;' && this.peek() === '&') this.i++;
        }
        const pipe = op === '|' || op === '|&';
        flush(pipe);
        if (!pipe) group = null;
        // After ;; ;& ;;& inside a case, the next words are a pattern.
        if ((op === ';;' || op === ';&') && this.cases > 0) this.casePattern = true;
      } else if (c === '<' || c === '>' || (isDigit(c) && this.fdRedirect())) {
        this.redirect(out, cur);
      } else {
        const w = this.word(out);
        group = null;
        // Reserved words count only unquoted and unescaped.
        if (!cur.words.length && w.plain && w.value === 'esac' && this.cases > 0) {
          this.cases--;
        }
        cur.words.push(w);
        // `case WORD in`: the pattern list starts after `in`.
        if (cur.words.length === 3 && cur.words[0].plain && cur.words[0].value === 'case' && w.plain && w.value === 'in') {
          flush();
          this.cases++;
          this.casePattern = true;
        }
      }
    }
    if (end === ')') throw new ShellSyntaxError('unterminated (');
    flush();
    this.hereDocBodies();
    this.currentScope = outerScope;
  }

  /**
   * Reads a case pattern up to its ')' (or `esac`): its words are patterns,
   * not commands. Substitutions in them still count as commands.
   */
  readCasePattern(out) {
    this.casePattern = false;
    const rest = this.s.slice(this.i);
    if (/^esac(?=[\s;&|)]|$)/.test(rest)) {
      this.i += 4;
      this.cases--;
      return;
    }
    if (this.peek() === '(') this.i++;
    while (this.i < this.s.length) {
      const c = this.peek();
      if (c === ' ' || c === '\t' || c === '\r' || c === '\n' || c === '|') {
        this.i++;
      } else if (c === ')') {
        this.i++;
        return;
      } else {
        const before = this.i;
        this.word(out);
        if (this.i === before) this.i++;
      }
    }
  }

  /** True when the digits at the cursor are a file descriptor before < or >. */
  fdRedirect() {
    let j = this.i;
    while (isDigit(this.s[j])) j++;
    return this.s[j] === '<' || this.s[j] === '>';
  }

  redirect(out, cur) {
    while (isDigit(this.peek())) this.i++;
    const c = this.peek();
    if (c === '<') {
      if (this.s.startsWith('<<<', this.i)) {
        this.i += 3;
        const w = this.targetWord(out);
        if (w) cur.data.push(w.value);
        return;
      }
      if (this.s.startsWith('<<', this.i)) {
        this.i += 2;
        let stripTabs = false;
        if (this.peek() === '-') {
          stripTabs = true;
          this.i++;
        }
        const w = this.targetWord(out);
        if (!w) throw new ShellSyntaxError('here-document without a delimiter');
        this.pending.push({ cmd: cur, delim: w.value, stripTabs });
        return;
      }
      this.i++;
      if (this.peek() === '&' || this.peek() === '>') this.i++;
    } else {
      this.i++;
      if (this.peek() === '>' || this.peek() === '&' || this.peek() === '|') this.i++;
    }
    this.redirectTarget(out);
  }

  redirectTarget(out) {
    this.targetWord(out);
  }

  targetWord(out) {
    while (this.peek() === ' ' || this.peek() === '\t') this.i++;
    if (this.i >= this.s.length || OPERATOR_CHARS.has(this.peek())) return null;
    return this.word(out);
  }

  /** Reads the bodies of the here-documents started on the line just ended. */
  hereDocBodies() {
    const docs = this.pending;
    this.pending = [];
    for (const doc of docs) {
      const lines = [];
      while (this.i < this.s.length) {
        let nl = this.s.indexOf('\n', this.i);
        if (nl === -1) nl = this.s.length;
        let line = this.s.slice(this.i, nl);
        this.i = Math.min(nl + 1, this.s.length);
        if (doc.stripTabs) line = line.replace(/^\t+/, '');
        if (line === doc.delim) break;
        lines.push(line);
      }
      doc.cmd.data.push(lines.join('\n'));
    }
  }

  /** Reads one word, pushing the commands of any substitution in it to `out`. */
  word(out) {
    let value = '';
    let dynamic = false;
    // Only unquoted, unescaped literal characters: what a reserved word needs.
    let plain = true;
    while (this.i < this.s.length) {
      const c = this.peek();
      if (c === '(' && !dynamic && /^[A-Za-z_][A-Za-z0-9_]*\+?=$/.test(value)) {
        // An array assignment, NAME=( … ): its elements are data.
        const start = this.i;
        this.i++;
        this.skipBalanced('(', ')', 1, out);
        value += this.s.slice(start, this.i);
        continue;
      }
      if (c === ' ' || c === '\t' || c === '\r' || OPERATOR_CHARS.has(c)) break;
      if (c === '\\' || c === "'" || c === '"' || c === '$' || c === '`') plain = false;
      if (c === '\\') {
        if (this.peek(1) === '\n') {
          this.i += 2;
        } else {
          value += this.peek(1) ?? '';
          this.i += 2;
        }
      } else if (c === "'") {
        const close = this.s.indexOf("'", this.i + 1);
        if (close === -1) throw new ShellSyntaxError("unterminated '");
        value += this.s.slice(this.i + 1, close);
        this.i = close + 1;
      } else if (c === '"') {
        const r = this.doubleQuoted(out);
        value += r.value;
        dynamic ||= r.dynamic;
      } else if (c === '$' && this.peek(1) === "'") {
        value += this.ansiC();
      } else if (c === '$' && this.peek(1) === '"') {
        this.i++;
        const r = this.doubleQuoted(out);
        value += r.value;
        dynamic ||= r.dynamic;
      } else if (c === '$' || c === '`') {
        const r = this.expansion(out);
        value += r;
        if (r !== '$') dynamic = true;
      } else {
        value += c;
        this.i++;
      }
    }
    return { value, dynamic, plain: plain && value.length > 0 };
  }

  doubleQuoted(out) {
    this.i++; // opening "
    let value = '';
    let dynamic = false;
    while (true) {
      if (this.i >= this.s.length) throw new ShellSyntaxError('unterminated "');
      const c = this.peek();
      if (c === '"') {
        this.i++;
        return { value, dynamic };
      }
      if (c === '\\') {
        const n = this.peek(1);
        if (n === '\n') {
          this.i += 2;
        } else if (n === '$' || n === '`' || n === '"' || n === '\\') {
          value += n;
          this.i += 2;
        } else {
          value += c;
          this.i++;
        }
      } else if (c === '$' || c === '`') {
        const r = this.expansion(out);
        value += r;
        if (r !== '$') dynamic = true;
      } else {
        value += c;
        this.i++;
      }
    }
  }

  ansiC() {
    this.i += 2; // $'
    let value = '';
    const map = { n: '\n', t: '\t', r: '\r', a: '\x07', b: '\b', e: '\x1b', E: '\x1b', f: '\f', v: '\v', '\\': '\\', "'": "'", '"': '"', '?': '?' };
    while (true) {
      if (this.i >= this.s.length) throw new ShellSyntaxError("unterminated $'");
      const c = this.peek();
      if (c === "'") {
        this.i++;
        return value;
      }
      if (c === '\\') {
        const n = this.peek(1);
        value += map[n] ?? '\\' + (n ?? '');
        this.i += 2;
      } else {
        value += c;
        this.i++;
      }
    }
  }

  /**
   * Reads an expansion starting at '$' or '`' and returns its source text.
   * Command substitutions are parsed, and their commands pushed to `out`.
   */
  expansion(out) {
    const start = this.i;
    const c = this.peek();
    if (c === '`') {
      this.i++;
      let body = '';
      while (true) {
        if (this.i >= this.s.length) throw new ShellSyntaxError('unterminated `');
        const d = this.peek();
        if (d === '`') {
          this.i++;
          break;
        }
        if (d === '\\' && (this.peek(1) === '`' || this.peek(1) === '\\' || this.peek(1) === '$')) {
          body += this.peek(1);
          this.i += 2;
        } else {
          body += d;
          this.i++;
        }
      }
      const inner = new Parser(body);
      inner.scopeCount = this.scopeCount + 1;
      inner.list(out, null, inner.scopeCount, this.currentScope);
      this.scopeCount = inner.scopeCount;
      return this.s.slice(start, this.i);
    }
    // c === '$'
    const n = this.peek(1);
    if (n === '(' && this.peek(2) === '(') {
      this.i += 3;
      this.skipBalanced('(', ')', 2, out);
      return this.s.slice(start, this.i);
    }
    if (n === '(') {
      this.i += 2;
      this.list(out, ')', ++this.scopeCount, this.currentScope);
      return this.s.slice(start, this.i);
    }
    if (n === '{') {
      this.i += 2;
      this.skipBalanced('{', '}', 1, out);
      return this.s.slice(start, this.i);
    }
    if (n !== undefined && /[A-Za-z0-9_@*#?$!-]/.test(n)) {
      this.i += 2;
      if (/[A-Za-z_]/.test(n)) {
        while (this.i < this.s.length && /[A-Za-z0-9_]/.test(this.peek())) this.i++;
      }
      return this.s.slice(start, this.i);
    }
    this.i++;
    return '$';
  }

  /**
   * Skips to the close of a ${ … }, $(( … )) or NAME=( … ), honouring quotes.
   * Command substitutions inside, as in ${x:-$(cmd)}, are read as commands.
   */
  skipBalanced(open, close, depth, out) {
    while (depth > 0) {
      if (this.i >= this.s.length) throw new ShellSyntaxError(`unterminated ${open}`);
      const c = this.peek();
      if (c === '\\') {
        this.i += 2;
      } else if (c === "'") {
        const end = this.s.indexOf("'", this.i + 1);
        if (end === -1) throw new ShellSyntaxError("unterminated '");
        this.i = end + 1;
      } else if (c === '"') {
        this.doubleQuoted(out);
      } else if (c === '$' || c === '`') {
        this.expansion(out);
      } else {
        if (c === open) depth++;
        else if (c === close) depth--;
        this.i++;
      }
    }
  }
}

function newCommand(scope = 0, parentScope = null) {
  return { words: [], data: [], pipeIn: null, piped: false, scope, parentScope };
}

/** One command holding the words and data of a group, for a pipe after it. */
function merged(cmds) {
  return { words: cmds.flatMap((c) => c.words), data: cmds.flatMap((c) => c.data), pipeIn: null, scope: cmds[0]?.scope ?? 0, parentScope: cmds[0]?.parentScope ?? null };
}

function isDigit(c) {
  return c !== undefined && c >= '0' && c <= '9';
}
