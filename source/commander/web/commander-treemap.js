// The Commander's treemap: what a directory is made of, by size on disk.
// The tree is the `root` of a `tree` line from /api/treemap: `TreeNode` in
// src/protocol.rs (n name, s bytes, c items, k children, rest gathered items,
// cloud how many of the bytes are in the cloud and not on this disk).
(function (root) {
  'use strict';

  // Place items (largest first) in a rectangle, each with an area after its
  // size and as square as can be. Returns [{node, x, y, w, h}].
  function squarify(nodes, x, y, w, h) {
    const items = nodes.filter(n => n.s > 0).sort((a, b) => b.s - a.s);
    const total = items.reduce((sum, n) => sum + n.s, 0);
    const out = [];
    if (!total || w <= 0 || h <= 0) return out;
    const scale = w * h / total;
    const worst = (big, small, sum, side) =>
      Math.max(side * side * big / (sum * sum), sum * sum / (side * side * small));
    let i = 0;
    while (i < items.length) {
      const side = Math.min(w, h), big = items[i].s * scale;
      let j = i + 1, sum = big, small = big;
      while (j < items.length) {
        const next = items[j].s * scale;
        if (worst(big, next, sum + next, side) > worst(big, small, sum, side)) break;
        sum += next;
        small = next;
        j++;
      }
      const thick = sum / side;
      let run = 0;
      for (; i < j; i++) {
        const len = items[i].s * scale / thick;
        out.push(w >= h ? { node: items[i], x, y: y + run, w: thick, h: len }
          : { node: items[i], x: x + run, y, w: len, h: thick });
        run += len;
      }
      if (w >= h) { x += thick; w -= thick; } else { y += thick; h -= thick; }
    }
    return out;
  }

  // The legend and the files it describes share the same color classes.
  const KINDS = [
    ['image', 'tm-image', /\.(a?png|jpe?g|gif|webp|avif|svg|bmp|ico|tiff?|heic|jxl|psd|raw|dng|cr2|nef)$/i],
    ['video', 'tm-video', /\.(mp4|m4v|mov|webm|ogv|mkv|avi|mpe?g)$/i],
    ['audio', 'tm-audio', /\.(mp3|wav|m4a|aac|og[ga]|opus|flac|aiff?|caf)$/i],
    ['archive, disk image', 'tm-archive', /\.(zip|gz|tgz|bz2|xz|zst|7z|rar|tar|dmg|iso|whl|jar|pack|pkg)$/i],
    ['model, data', 'tm-data', /\.(safetensors|gguf|onnx|pt|pth|bin|npy|npz|parquet|arrow|sqlite3?|db|csv|jsonl?|h5)$/i],
    ['program', 'tm-program', /\.(so|dylib|a|o|rlib|rmeta|exe|dll|node|wasm|class|pyc|metallib)$/i],
    ['text, code', 'tm-text', /\.(txt|md|py|pyi|js|mjs|cjs|jsx|ts|tsx|css|html?|rs|c|cc|cpp|h|hpp|go|java|rb|sh|swift|m|mm|toml|ya?ml|xml|map|lock|log|pdf|tex|sql|ipynb)$/i],
  ];
  const OTHER = ['other', 'tm-other'];
  const kindOf = name => KINDS.find(k => k[2].test(name)) || OTHER;

  // What of a node is in the cloud, in words: "all of it in the cloud",
  // "1.2 MB of it in the cloud", or '' when nothing is. `size` writes a
  // number of bytes.
  function cloudShare(node, size) {
    if (!node.cloud) return '';
    return node.cloud >= node.s ? 'all of it in the cloud' : size(node.cloud) + ' of it in the cloud';
  }

  // Whether the node is a file whose content is in the cloud.
  const isCloudFile = node => !node.k && !node.rest && Boolean(node.cloud);

  if (typeof module !== 'undefined' && module.exports) {
    module.exports = { squarify, kindOf, cloudShare, isCloudFile };
    return;
  }

  const GAP = 2;

  function make(tag, cls, text) {
    const e = document.createElement(tag);
    if (cls) e.className = cls;
    if (text !== undefined) e.textContent = text;
    return e;
  }

  // Show `tree` in the element `box`. `path` is the directory's path and
  // `size` writes a number of bytes. Returns {zoomOut}: false at the top.
  function show(box, tree, path, size) {
    const crumbs = make('div', 'tm-crumbs'), map = make('div', 'tm-map'), legend = make('div', 'tm-legend');
    KINDS.concat([OTHER]).forEach(([name, cls]) => {
      const item = make('span', '', name);
      item.prepend(make('i', cls));
      legend.append(item);
    });
    // A file in the cloud has its kind's colour, with stripes over it.
    const cloudItem = make('span', '', 'in the cloud, not on this disk');
    cloudItem.prepend(make('i', OTHER[1] + ' cloud'));
    legend.append(cloudItem);
    box.replaceChildren(crumbs, map, legend);
    let trail = [tree];   // from the top to the directory that fills the map
    const share = bytes => {
      const pct = 100 * bytes / (trail[trail.length - 1].s || 1);
      return (pct >= 10 ? pct.toFixed(0) : pct.toFixed(1)) + '%';
    };

    // `above` is the directories between the one that fills the map and `node`.
    function cell(node, at, above, line) {
      const e = make('div', 'tm-cell');
      const w = at.w - GAP, h = at.h - GAP;
      Object.assign(e.style, { left: at.x + 'px', top: at.y + 'px', width: w + 'px', height: h + 'px' });
      const name = node.rest ? node.rest.toLocaleString() + ' smaller items' : node.n;
      const inCloud = isCloudFile(node) ? 'in the cloud, not on this disk' : cloudShare(node, size);
      e.title = above.concat([{ n: name }]).map(n => n.n).join('/') + '\n' + size(node.s) + ', ' + share(node.s) +
        (node.k ? '\n' + node.c.toLocaleString() + ' items' : '') + (inCloud ? '\n' + inCloud : '');
      const showName = w > 2.5 * line && h >= line + 2;
      if (showName) {
        const label = make('span', 'tm-name', name + (node.k ? '/' : ''));
        e.append(label);
        if (node.k && w > 7 * line) label.append(make('span', 'tm-size', size(node.s)));
        if (!node.k && w > 5 * line && h >= 2 * (line + 1)) e.append(make('span', 'tm-size', size(node.s)));
      }
      if (node.k) {
        e.classList.add('dir');
        e.zoom = above.concat([node]);
        const head = showName ? line + 2 * GAP : GAP;
        if (w > 20 && h > head + 12) {
          squarify(node.k, GAP, head, w - GAP, h - head).forEach(b => {
            if (b.w > 3 && b.h > 3) e.append(cell(b.node, b, above.concat([node]), line));
          });
        }
      } else {
        e.classList.add(node.rest ? 'tm-rest' : kindOf(node.n)[1]);
        if (isCloudFile(node)) e.classList.add('cloud');
      }
      return e;
    }

    function draw() {
      const here = trail[trail.length - 1];
      crumbs.replaceChildren();
      trail.forEach((node, i) => {
        if (i) crumbs.append(' › ');
        const b = make(i === trail.length - 1 ? 'b' : 'button', '', node.n);
        if (b.tagName === 'BUTTON') {
          b.type = 'button';
          b.addEventListener('click', () => { trail = trail.slice(0, i + 1); draw(); });
        }
        crumbs.append(b);
      });
      const inCloud = cloudShare(here, size);
      crumbs.append(' — ' + size(here.s) + ', ' + here.c.toLocaleString() + ' items' + (inCloud ? ', ' + inCloud : ''));
      crumbs.title = path;

      // The breadcrumb and legend take their space before the first measurement.
      // Reserve a line for each directory label at the current font size.
      const line = Math.ceil(parseFloat(getComputedStyle(map).lineHeight));
      map.replaceChildren(...squarify(here.k, 0, 0, map.clientWidth + GAP, map.clientHeight + GAP)
        .filter(b => b.w > 3 && b.h > 3).map(b => cell(b.node, b, [], line)));
      if (!map.firstChild) map.append(make('div', 'cmd-note', 'Nothing here takes up space on the disk.'));
    }

    map.addEventListener('click', e => {
      const at = e.target.closest('.tm-cell.dir');
      if (!at) return;
      trail = trail.concat(at.zoom);
      draw();
    });
    // A clicked button must not take the keyboard from the panels.
    crumbs.addEventListener('mousedown', e => e.preventDefault());
    // Also the first drawing: an observer reports once when it starts.
    new ResizeObserver(draw).observe(map);

    return {
      zoomOut() {
        if (trail.length === 1) return false;
        trail = trail.slice(0, -1);
        draw();
        return true;
      },
    };
  }

  root.commanderTreemap = { show };
})(typeof window !== 'undefined' ? window : this);
