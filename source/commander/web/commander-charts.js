// The Commander's other drawings: what is where in a file and when the lines
// of a log were written (insight), how old and how large the files of a
// directory are (age), and on which days they were last modified (calendar).
// What is drawn comes from the Commander as src/protocol.rs has it: `Strip`,
// `Timeline`, `DatedFile` and `Day`.
(function (root) {
  'use strict';

  const DAY = 24 * 3600;
  const two = n => String(n).padStart(2, '0');
  const count = n => n.toLocaleString('en-US');
  const plural = (n, one, many) => count(n) + ' ' + (n === 1 ? one : many);

  // ---- the parts of a file ----

  // The kinds of a part, in the order the legend has them, with what each is
  // called.
  const PARTS = [
    ['text', 'text'],
    ['dense', 'compressed or encrypted'],
    ['other', 'other bytes'],
    ['filler', 'one byte repeated'],
  ];
  const partName = kind => (PARTS.find(part => part[0] === kind) || [kind, kind])[1];

  // The parts of a strip with those of one kind that follow each other put
  // together: [{kind, from, to, parts}], where `from` and `to` are bytes of
  // the file of `size` bytes, the last not included.
  function runsOfParts(strip, size) {
    const runs = [], length = strip.part_length, all = strip.parts.length;
    strip.parts.forEach((kind, index) => {
      const to = index === all - 1 ? size : (index + 1) * length;
      const last = runs[runs.length - 1];
      if (last && last.kind === kind) { last.to = to; last.parts++; }
      else runs.push({ kind, from: index * length, to, parts: 1 });
    });
    return runs;
  }

  // How much of the file is of each kind: [[kind, share from 0 to 1]], in the
  // order of the legend, without the kinds there are none of.
  function sharesOfParts(runs, size) {
    return PARTS
      .map(([kind]) => [kind, runs.filter(run => run.kind === kind).reduce((sum, run) => sum + run.to - run.from, 0) / size])
      .filter(share => share[1] > 0);
  }

  // A share as a percentage; one that rounds to nothing is said to be under 1%.
  function percent(share) {
    return share > 0 && share < 0.01 ? 'under 1%' : Math.round(share * 100) + '%';
  }

  // ---- the times of a log ----

  // A moment of a log, in seconds since 1970 of its own clock, as exactly as
  // bars of `step` seconds need it: "1999-01-02 10:00". A log without years
  // says none.
  function momentInWords(seconds, step, withoutYear) {
    const at = new Date(seconds * 1000);
    const day = (withoutYear ? '' : at.getUTCFullYear() + '-') + two(at.getUTCMonth() + 1) + '-' + two(at.getUTCDate());
    if (step >= DAY) return day;
    return day + ' ' + two(at.getUTCHours()) + ':' + two(at.getUTCMinutes()) + (step < 60 ? ':' + two(at.getUTCSeconds()) : '');
  }

  // How long a bar is: "10 minutes".
  function stepInWords(step) {
    const units = [[DAY, 'day', 'days'], [3600, 'hour', 'hours'], [60, 'minute', 'minutes'], [1, 'second', 'seconds']];
    const [length, one, many] = units.find(unit => step >= unit[0]);
    return plural(step / length, one, many);
  }

  // What a bar of a timeline says: when it is, how many lines, and how many
  // of them speak of an error.
  function barInWords(timeline, index) {
    const lines = timeline.lines[index], errors = timeline.errors[index];
    return momentInWords(timeline.start + index * timeline.step, timeline.step, timeline.without_year) + ': ' +
      plural(lines, 'line', 'lines') + (errors ? ', ' + plural(errors, 'speaks', 'speak') + ' of an error' : '');
  }

  // ---- days ----

  const MONTHS = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec'];
  // A day by its number, counted from 1970-01-01: "1999-01-02".
  function dayInWords(day) {
    const at = new Date(day * DAY * 1000);
    return at.getUTCFullYear() + '-' + two(at.getUTCMonth() + 1) + '-' + two(at.getUTCDate());
  }
  // The day of the week, 0 for Sunday. The first day of 1970 was a Thursday.
  const weekday = day => (((day + 4) % 7) + 7) % 7;
  const firstDayOf = year => Date.UTC(year, 0, 1) / 1000 / DAY;

  // The days with files, by year, the latest year first: [{year, first,
  // length, offset, days, files}]. `first` is the number of its first day,
  // `length` how many days it has, and `offset` how many places of the first
  // column stay empty when weeks begin on `weekStart` (0 for Sunday).
  function yearsOf(days, weekStart) {
    const years = new Map();
    days.forEach(day => {
      const year = new Date(day.day * DAY * 1000).getUTCFullYear();
      if (!years.has(year)) {
        const first = firstDayOf(year);
        years.set(year, {
          year, first, length: firstDayOf(year + 1) - first, offset: (weekday(first) - weekStart + 7) % 7, days: [], files: 0,
        });
      }
      const one = years.get(year);
      one.days.push(day);
      one.files += day.files;
    });
    return [...years.values()].sort((a, b) => b.year - a.year);
  }

  // How dark a day is, from 1 to 4, beside the day with the most files. The
  // steps go by the logarithm: an archive that was unpacked on one day would
  // otherwise leave every other day pale.
  function shadeOf(files, most) {
    if (most <= 1) return 4;
    return Math.min(4, 1 + Math.floor(4 * Math.log(files) / Math.log(most)));
  }

  // The changes of this browser's clock, as the Commander is asked with them:
  // "FROM:MINUTES,…". `minutesAhead` tells what the clock is ahead of UTC at
  // a moment in seconds since 1970, and `until` is the last moment that
  // matters. The clock is looked at every four weeks, and between two looks
  // that differ the change is searched for to the minute.
  function zoneInWords(minutesAhead, until) {
    const changes = [[0, minutesAhead(0)]];
    for (let at = 0; at < until; at += 28 * DAY) {
      const before = changes[changes.length - 1][1];
      let low = at, high = at + 28 * DAY;
      const after = minutesAhead(high);
      if (after === before) continue;
      while (high - low > 60) {
        const middle = Math.floor((low + high) / 120) * 60;
        if (minutesAhead(middle) === before) low = middle; else high = middle;
      }
      changes.push([high, after]);
    }
    return changes.map(change => change.join(':')).join(',');
  }

  // ---- age and size ----

  const HOUR = 3600;
  const AGES = [
    [HOUR, '1 hour'], [6 * HOUR, '6 hours'], [DAY, '1 day'], [7 * DAY, '1 week'], [30 * DAY, '1 month'], [91 * DAY, '3 months'],
    [365 * DAY, '1 year'], [2 * 365 * DAY, '2 years'], [5 * 365 * DAY, '5 years'], [10 * 365 * DAY, '10 years'], [20 * 365 * DAY, '20 years'],
  ];

  // Where the files are drawn in a field of `width` by `height`: the age
  // across, the oldest at the left, and the size up, both by the logarithm.
  // Returns {dots: [{file, x, y}], ages: [{x, label}], sizes: [{y, bytes}]}.
  // A file younger than an hour, or with a time still to come, is drawn as an
  // hour old, and one that takes up nothing is left out.
  function placeByAge(files, now, width, height) {
    const shown = files.filter(file => file.bytes > 0);
    if (!shown.length) return { dots: [], ages: [], sizes: [] };
    const ageOf = file => Math.max(HOUR, now - file.mtime);
    // A little room around the outermost dots, also when there is but one.
    const range = values => {
      const low = Math.log10(Math.min(...values)), high = Math.log10(Math.max(...values));
      const room = Math.max(0.15, (high - low) * 0.04);
      return [low - room, high + room];
    };
    const [young, old] = range(shown.map(ageOf)), [small, large] = range(shown.map(file => file.bytes));
    const x = age => width * (old - Math.log10(age)) / (old - young);
    const y = bytes => height * (large - Math.log10(bytes)) / (large - small);
    const inside = (value, low, high) => Math.log10(value) >= low && Math.log10(value) <= high;
    const sizes = [];
    for (let power = Math.ceil(small); power <= large; power++) sizes.push({ y: y(10 ** power), bytes: 10 ** power });
    const ages = AGES.filter(([age]) => inside(age, young, old)).map(([age, label]) => ({ x: x(age), label }));
    // Files of about one age may have none of these ages among them; the
    // middle is named then, so that the drawing says how old they are.
    if (!ages.length) {
      const middle = 10 ** ((young + old) / 2);
      const label = middle < 2 * DAY ? plural(Math.round(middle / HOUR), 'hour', 'hours') : plural(Math.round(middle / DAY), 'day', 'days');
      ages.push({ x: width / 2, label });
    }
    return {
      dots: shown.map(file => ({ file, x: x(ageOf(file)), y: y(file.bytes) })),
      ages,
      sizes,
    };
  }

  // The dot nearest to a place, or null when none is within `reach`.
  function nearestDot(dots, x, y, reach) {
    let best = null, distance = reach;
    dots.forEach(dot => {
      const d = Math.hypot(dot.x - x, dot.y - y);
      if (d <= distance) { best = dot; distance = d; }
    });
    return best;
  }

  if (typeof module !== 'undefined' && module.exports) {
    module.exports = {
      runsOfParts, sharesOfParts, percent, momentInWords, stepInWords, barInWords, dayInWords, yearsOf, shadeOf,
      zoneInWords, placeByAge, nearestDot,
    };
    return;
  }

  // ---- the drawing ----

  function make(tag, cls, text) {
    const e = document.createElement(tag);
    if (cls) e.className = cls;
    if (text !== undefined) e.textContent = text;
    return e;
  }
  function draw(tag, attributes, text) {
    const e = document.createElementNS('http://www.w3.org/2000/svg', tag);
    Object.entries(attributes || {}).forEach(([name, value]) => e.setAttribute(name, value));
    if (text !== undefined) e.textContent = text;
    return e;
  }
  // A row of colors with what each stands for: [[class, words]].
  function legend(entries) {
    const box = make('div', 'cc-legend');
    entries.forEach(([cls, words]) => {
      const entry = make('span', '', words);
      entry.prepend(make('i', cls));
      box.append(entry);
    });
    return box;
  }
  // The line that tells what the pointer is on, and what to do before that.
  function teller(resting) {
    const line = make('div', 'cc-told', resting);
    return { line, tell: words => { line.textContent = words || resting; line.classList.toggle('on', !!words); } };
  }

  // The parts of a file of `size` bytes as a band, from its first byte to its
  // last. `readAt(offset, box)` is called for a click, with the byte clicked
  // on and an element to show what is there in.
  function strip(found, size, formatSize, readAt) {
    const box = make('div', 'cc-strip-box'), band = make('div', 'cc-strip'), there = make('div', 'cc-there');
    const runs = runsOfParts(found, size), shares = sharesOfParts(runs, size);
    const told = teller('The file from its first byte to its last. Click to see the bytes at a place.');
    band.setAttribute('role', 'img');
    band.setAttribute('aria-label', 'What is where in the file: ' +
      shares.map(([kind, share]) => partName(kind) + ' ' + percent(share)).join(', '));
    runs.forEach(run => {
      const part = make('i', 'cc-' + run.kind);
      part.style.flexGrow = run.to - run.from;
      band.append(part);
    });
    const offsetAt = event => {
      const area = band.getBoundingClientRect();
      const at = Math.max(0, Math.min(0.999999, (event.clientX - area.left) / area.width));
      return Math.floor(at * size);
    };
    band.addEventListener('mousemove', event => {
      const at = offsetAt(event), run = runs.find(one => at < one.to);
      told.tell(formatSize(at) + ' into the file: ' + partName(run.kind) + ', from ' + formatSize(run.from) + ' to ' + formatSize(run.to));
    });
    band.addEventListener('mouseleave', () => told.tell(null));
    band.addEventListener('click', event => {
      const at = offsetAt(event);
      band.querySelectorAll('b').forEach(mark => mark.remove());
      const mark = make('b', '');
      mark.style.left = 100 * at / size + '%';
      band.append(mark);
      readAt(at, there);
    });
    box.append(band, told.line, legend(shares.map(([kind, share]) => ['cc-' + kind, partName(kind) + ' ' + percent(share)])), there);
    return box;
  }

  // The lines of a log by when they were written: a bar for each stretch of
  // time, the lines that speak of an error at its foot.
  function timeline(found) {
    const box = make('div', 'cc-timeline-box'), bars = make('div', 'cc-timeline');
    const most = Math.max(...found.lines), errors = found.errors.reduce((sum, n) => sum + n, 0);
    const told = teller('A bar is ' + stepInWords(found.step) + '; the highest is ' + plural(most, 'line', 'lines') + '.');
    bars.setAttribute('role', 'img');
    bars.setAttribute('aria-label', 'How many lines were written when');
    found.lines.forEach((lines, index) => {
      const bar = make('i', '');
      // What there is any of is drawn at least a little.
      const tall = n => n ? 'max(2px,' + 100 * n / most + '%)' : '0';
      const rest = make('u', ''), wrong = make('b', '');
      rest.style.height = tall(lines - found.errors[index]);
      wrong.style.height = tall(found.errors[index]);
      bar.append(rest, wrong);
      bar.addEventListener('mouseenter', () => told.tell(barInWords(found, index)));
      bars.append(bar);
    });
    bars.addEventListener('mouseleave', () => told.tell(null));
    const axis = make('div', 'cc-axis');
    [0, found.lines.length - 1].forEach(index => axis.append(
      make('span', '', momentInWords(found.start + index * found.step, found.step, found.without_year))));
    box.append(bars, axis, told.line);
    if (errors) {
      box.append(legend([
        ['cc-line', 'lines with a time, ' + count(found.dated)],
        ['cc-error', 'of them speaking of an error, ' + count(errors)],
      ]));
    }
    return box;
  }

  // The files of a directory by their age and size, a dot for each, in the
  // element `box`. `tell` puts a file in words, and `open` is given the file
  // whose dot is clicked.
  function age(box, files, { formatSize, tell, open }) {
    const LEFT = 62, BOTTOM = 24, TOP = 8, RIGHT = 10, REACH = 24;
    const told = teller('Old and large files are at the upper left. Point at a dot for its file, and click to go to it.');
    const field = make('div', 'cc-age');
    box.replaceChildren(told.line, field);
    let placed = { dots: [] }, lit = null, ring = null;
    function redraw() {
      const width = field.clientWidth - LEFT - RIGHT, height = field.clientHeight - TOP - BOTTOM;
      if (width < 40 || height < 40) return field.replaceChildren();
      placed = placeByAge(files, Date.now() / 1000, width, height);
      lit = null;
      if (!placed.dots.length) return field.replaceChildren(make('div', 'cmd-note', 'No file here takes up space on the disk.'));
      const svg = draw('svg', { width: field.clientWidth, height: field.clientHeight, role: 'img', 'aria-label': 'Files by age and size' });
      const inner = draw('g', { transform: 'translate(' + LEFT + ' ' + TOP + ')' });
      placed.sizes.forEach(({ y, bytes }) => inner.append(
        draw('line', { class: 'cc-grid', x1: 0, x2: width, y1: y, y2: y }),
        draw('text', { x: -8, y: y + 4, 'text-anchor': 'end' }, formatSize(bytes).replace('.0', ''))));
      let free = -Infinity;
      placed.ages.slice().sort((a, b) => a.x - b.x).forEach(({ x, label }) => {
        // An age whose name would run into the one before it is left out.
        if (x - 28 < free) return;
        free = x + 32;
        inner.append(draw('line', { class: 'cc-grid', x1: x, x2: x, y1: 0, y2: height }));
        inner.append(draw('text', { x, y: height + 17, 'text-anchor': 'middle' }, label));
      });
      placed.dots.forEach(({ x, y }) => inner.append(draw('circle', { cx: x, cy: y, r: 4 })));
      ring = draw('circle', { class: 'cc-ring', r: 7, visibility: 'hidden' });
      inner.append(ring);
      svg.append(inner);
      field.replaceChildren(svg);
    }
    const point = event => {
      const area = field.getBoundingClientRect();
      lit = nearestDot(placed.dots, event.clientX - area.left - LEFT, event.clientY - area.top - TOP, REACH);
      field.classList.toggle('on', !!lit);
      if (ring) {
        ring.setAttribute('visibility', lit ? 'visible' : 'hidden');
        if (lit) { ring.setAttribute('cx', lit.x); ring.setAttribute('cy', lit.y); }
      }
      told.tell(lit ? tell(lit.file) : null);
    };
    field.addEventListener('mousemove', point);
    field.addEventListener('mouseleave', () => {
      lit = null;
      if (ring) ring.setAttribute('visibility', 'hidden');
      told.tell(null);
    });
    field.addEventListener('click', event => { point(event); if (lit) open(lit.file); });
    // Also the first drawing: an observer reports once when it starts.
    new ResizeObserver(redraw).observe(field);
  }

  // The day weeks begin on where the reader is, 0 for Sunday; Monday where
  // the browser does not say.
  function weekStart() {
    try {
      const locale = new Intl.Locale(navigator.language);
      const info = locale.getWeekInfo ? locale.getWeekInfo() : locale.weekInfo;
      return info.firstDay % 7;
    } catch (error) { return 1; }
  }

  // The days on which files were last modified, a year to a block, in the
  // element `box`. A click on a day lists its largest files under the year;
  // `open` is given the one that is clicked.
  function calendar(box, days, { formatSize, open }) {
    const STEP = 13, SIDE = 11, LEFT = 30, TOP = 16;
    const starts = weekStart(), years = yearsOf(days, starts), most = Math.max(0, ...days.map(day => day.files));
    const told = teller('The days files were last modified on. Point at a day for its count, and click for its largest files.');
    const scale = make('span', 'cc-scale', 'fewer files');
    [1, 2, 3, 4].forEach(shade => scale.append(make('i', 'cc-shade' + shade)));
    scale.append('more');
    told.line.classList.add('cc-top');
    box.replaceChildren(told.line);
    if (!years.length) return box.append(make('div', 'cmd-note', 'There are no files here.'));
    box.append(scale);
    let chosen = null;
    years.forEach(year => {
      const block = make('section', 'cc-year'), list = make('div', 'cc-files');
      block.append(make('h3', '', String(year.year)), make('span', 'cc-count', plural(year.files, 'file', 'files')));
      const svg = draw('svg', { viewBox: '0 0 ' + (LEFT + 54 * STEP) + ' ' + (TOP + 7 * STEP) });
      const place = day => {
        const at = day - year.first + year.offset;
        return { x: LEFT + Math.floor(at / 7) * STEP, y: TOP + (at % 7) * STEP };
      };
      MONTHS.forEach((name, month) => {
        const { x } = place(Date.UTC(year.year, month, 1) / 1000 / DAY);
        svg.append(draw('text', { x, y: 10 }, name));
      });
      ['Sun', 'Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat'].forEach((name, index) => {
        const row = (index - starts + 7) % 7;
        if (row % 2 === 0) svg.append(draw('text', { x: 0, y: TOP + row * STEP + 9 }, name));
      });
      // The days without files are one drawing.
      let empty = '';
      for (let day = year.first; day < year.first + year.length; day++) {
        const { x, y } = place(day);
        empty += 'M' + x + ' ' + y + 'h' + SIDE + 'v' + SIDE + 'h-' + SIDE + 'z';
      }
      svg.append(draw('path', { class: 'cc-empty', d: empty }));
      year.days.forEach(day => {
        const { x, y } = place(day.day);
        const square = draw('rect', { class: 'cc-shade' + shadeOf(day.files, most), x, y, width: SIDE, height: SIDE, rx: 2 });
        const words = dayInWords(day.day) + ': ' + plural(day.files, 'file', 'files') + ', ' + formatSize(day.bytes);
        square.addEventListener('mouseenter', () => told.tell(words));
        square.addEventListener('mouseleave', () => told.tell(null));
        square.addEventListener('click', () => {
          if (chosen) { chosen.square.classList.remove('on'); chosen.list.replaceChildren(); }
          if (chosen && chosen.square === square) { chosen = null; return; }
          chosen = { square, list };
          square.classList.add('on');
          list.append(make('div', 'cc-day', words));
          day.largest.forEach(file => {
            const row = make('button', '');
            row.type = 'button';
            row.title = 'Go to ' + file.path;
            const name = make('span', 'path');
            name.append(make('bdi', '', file.path));
            row.append(name, make('span', 'size', formatSize(file.bytes)));
            row.addEventListener('mousedown', event => event.preventDefault());
            row.addEventListener('click', () => open(file));
            list.append(row);
          });
          const more = day.files - day.largest.length;
          if (more > 0) list.append(make('div', 'cmd-note', 'and ' + plural(more, 'smaller file', 'smaller files')));
        });
        svg.append(square);
      });
      block.append(svg, list);
      box.append(block);
    });
  }

  root.commanderCharts = { strip, timeline, age, calendar, zoneInWords };
})(typeof window !== 'undefined' ? window : this);
