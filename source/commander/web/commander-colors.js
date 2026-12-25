// Finds the colors of a text: which stretches of it are a keyword, a string,
// a number and so on. It runs as a worker of its own beside the Commander's
// page, so the page goes on while a long text is read, and a text that takes
// too long is ended with its worker.
//
// The page sends the parts of one text in their order:
//   { begin, grammar, text }
//     begin     whether the part is the first of another text
//     grammar   how the text is read, given with the first part
//     text      the part
// and each part is answered with its colors:
//   { spans, kinds }
//     spans     three numbers for each colored stretch, in their order: where
//               it begins and ends, in characters of the part, and the place
//               of its kind in `kinds`
//     kinds     the names of the kinds
// What has no color is in no stretch.
(function (scope) {
  'use strict';

  // The kinds that have a color of their own (`.hljs-…` in commander.css). Any
  // other that the library tells apart is left as plain text.
  const KINDS = [
    'keyword', 'name', 'selector-tag', 'template-tag', 'doctag',
    'title', 'section', 'built_in', 'type',
    'attr', 'attribute', 'property', 'variable', 'template-variable', 'selector-class', 'selector-id',
    'selector-attr', 'selector-pseudo', 'strong', 'emphasis',
    'string', 'regexp', 'link', 'char', 'code',
    'number', 'literal', 'symbol', 'bullet', 'meta',
    'comment', 'quote',
    'addition', 'deletion',
    'column-1', 'column-2', 'column-3', 'column-4', 'column-5',
  ];
  const NUMBER_OF_KIND = new Map(KINDS.map((kind, index) => [kind, index]));

  // How many colors the columns of a table take turns with. The first of them
  // is that of plain text.
  const COLUMN_COLORS = 6;

  // Collects stretches in the order of the text. One that goes on where the
  // last one ended, in the same kind, makes that one longer.
  function collector() {
    const spans = [];
    return {
      spans,
      add(from, to, kind) {
        if (kind === undefined || from >= to) return;
        const last = spans.length - 3;
        if (last >= 0 && spans[last + 1] === from && spans[last + 2] === kind) spans[last + 1] = to;
        else spans.push(from, to, kind);
      },
    };
  }

  // The kind of a scope of the library: its first word, so that
  // `title.function` is a title.
  const kindOfScope = name => NUMBER_OF_KIND.get(name.split('.')[0]);

  // Adds the stretches of `text`, which begins at `at`, as the library reads
  // it. A stretch within another has its own kind, or none. Returns whether
  // the library gave back every character it was given.
  function addFromLibrary(hljs, language, text, at, add) {
    const answer = hljs.highlight(text, { language, ignoreIllegals: true });
    let place = at;
    const walk = (node, kind) => {
      for (const child of node.children) {
        if (typeof child === 'string') {
          add(place, place + child.length, kind);
          place += child.length;
        } else {
          walk(child, child.scope ? kindOfScope(child.scope) : kind);
        }
      }
    };
    walk(answer._emitter.rootNode, undefined);
    return place === at + text.length;
  }

  // The character that stands between the fields of a table: the one of these
  // that its first line has most of outside quotes, and a comma for a line
  // with none of them.
  function separatorOf(text) {
    const end = text.search(/[\r\n]/);
    const line = (end < 0 ? text : text.slice(0, end)).replace(/"[^"]*"/g, '');
    let best = ',', most = 0;
    for (const one of [',', ';', '\t', '|']) {
      const count = line.split(one).length - 1;
      if (count > most) { best = one; most = count; }
    }
    return best;
  }

  // Adds the fields of a table, each in the color of its column. A field in
  // quotes may hold separators and line breaks; a quote in it is doubled.
  function addTable(text, add) {
    const separator = separatorOf(text);
    let column = 0, begins = 0, quoted = false;
    const ends = at => {
      const color = column % COLUMN_COLORS;
      if (color > 0) add(begins, at, NUMBER_OF_KIND.get('column-' + color));
    };
    for (let at = 0; at < text.length; at++) {
      const one = text[at];
      if (one === '"') {
        // A quote within a field that has none around it is a letter of it.
        if (quoted || at === begins) quoted = !quoted;
        else if (text[at - 1] === '"') quoted = true;
      } else if (quoted) {
        continue;
      } else if (one === separator) {
        ends(at);
        column++;
        begins = at + 1;
      } else if (one === '\n' || one === '\r') {
        ends(at);
        column = 0;
        begins = at + 1;
      }
    }
    ends(text.length);
  }

  // Adds the lines of a text that holds one JSON value in each. Every line is
  // read by itself: one that is cut short says nothing about the next.
  function addJsonLines(hljs, text, add) {
    let at = 0;
    for (const line of text.split('\n')) {
      if (line) addFromLibrary(hljs, 'json', line, at, add);
      at += line.length + 1;
    }
  }

  // Adds the lines of a diff. How many lines a hunk has is said at its head,
  // so within it the first character alone tells what a line is: a removed
  // line that reads `-- x` is not taken for the head of a file.
  function addDiff(text, add) {
    const kind = name => NUMBER_OF_KIND.get(name);
    let at = 0, before = 0, after = 0;
    for (const line of text.split('\n')) {
      const end = at + line.length, first = line[0];
      const hunk = /^@@ -\d+(?:,(\d+))? \+\d+(?:,(\d+))? @@/.exec(line);
      if (before > 0 || after > 0) {
        if (first === '+') { add(at, end, kind('addition')); after--; }
        else if (first === '-') { add(at, end, kind('deletion')); before--; }
        else if (first === '\\') add(at, end, kind('comment'));
        else { before--; after--; }
      } else if (hunk) {
        before = hunk[1] === undefined ? 1 : Number(hunk[1]);
        after = hunk[2] === undefined ? 1 : Number(hunk[2]);
        add(at, at + hunk[0].length, kind('meta'));
        add(at + hunk[0].length, end, kind('comment'));
      } else if (/^@@@+ .* @@@+/.test(line)) {
        add(at, end, kind('meta'));
      } else if (/^(?:diff |--- |\+\+\+ |Index: )/.test(line)) {
        add(at, end, kind('title'));
      } else if (/^(?:index |new file|deleted file|old mode|new mode|similarity |dissimilarity |rename |copy |Binary files|\\|=+$)/.test(line)) {
        add(at, end, kind('comment'));
      } else if (/^ ?[+>]/.test(line)) {
        add(at, end, kind('addition'));
      } else if (/^ ?[-<]/.test(line)) {
        add(at, end, kind('deletion'));
      }
      at = end + 1;
    }
  }

  // The instructions of a Dockerfile, which the library does not know.
  function dockerfile(hljs) {
    return {
      name: 'Dockerfile',
      case_insensitive: true,
      contains: [
        hljs.HASH_COMMENT_MODE,
        {
          scope: 'keyword',
          begin: /^[ \t]*(?:from|run|cmd|label|maintainer|expose|env|add|copy|entrypoint|volume|user|workdir|arg|onbuild|stopsignal|healthcheck|shell)\b/,
        },
        { scope: 'keyword', begin: /\bas\b(?=[ \t]+\S+[ \t]*$)/ },
        { scope: 'attr', begin: /--[a-z-]+(?==)/ },
        { scope: 'variable', begin: /\$(?:\{[^}\n]*\}|\w+)/ },
        hljs.QUOTE_STRING_MODE,
        hljs.APOS_STRING_MODE,
      ],
    };
  }

  // The stretches of the whole of `text`, three numbers for each. None when
  // the library lost a character, since every color after it would be out of
  // its place.
  function spansOf(hljs, grammar, text) {
    const { spans, add } = collector();
    if (grammar === 'csv') {
      addTable(text, add);
    } else if (grammar === 'diff') {
      addDiff(text, add);
    } else if (grammar === 'jsonl') {
      addJsonLines(hljs, text, add);
    } else {
      if (grammar === 'dockerfile' && !hljs.getLanguage(grammar)) hljs.registerLanguage(grammar, dockerfile);
      if (!hljs.getLanguage(grammar) || !addFromLibrary(hljs, grammar, text, 0, add)) return [];
    }
    return spans;
  }

  // The stretches of `spans` from the character `from` on, counted from there.
  function spansFrom(spans, from) {
    const kept = [];
    for (let i = 0; i < spans.length; i += 3) {
      if (spans[i + 1] > from) kept.push(Math.max(spans[i] - from, 0), spans[i + 1] - from, spans[i + 2]);
    }
    return kept;
  }

  if (typeof module !== 'undefined' && module.exports) {
    module.exports = { KINDS, spansOf, spansFrom, separatorOf };
    return;
  }

  scope.importScripts('vendor/highlight.min.js');
  // The text so far. A part is read together with those before it: a comment
  // may have begun in one of them.
  let grammar = '', text = '';
  scope.addEventListener('message', event => {
    const part = event.data;
    if (part.begin) { grammar = part.grammar; text = ''; }
    const from = text.length;
    text += part.text;
    const spans = Uint32Array.from(spansFrom(spansOf(scope.hljs, grammar, text), from));
    scope.postMessage({ spans, kinds: KINDS }, [spans.buffer]);
  });
})(typeof self !== 'undefined' ? self : this);
