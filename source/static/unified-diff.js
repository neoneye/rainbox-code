// The shared grid owns execution and history. Fetch full patches only on demand.
window.unifiedDiff = (() => {
  const $ = id => document.getElementById(id);
  const fixture = JSON.parse($('fixture').textContent);
  const cases = fixture.cases;
  const selected = new Set();
  const compare = $('compare'), plain = $('include-plain');

  function onOptionsChanged(redraw) {
    compare.onchange = () => {
      selected.clear();
      redraw();
    };
    plain.onchange = redraw;
  }

  function visibleState(state) {
    $('plain-option').hidden = !state.targets.some(t => t.plain_only);
    if (state.running && state.targets.some(t => t.plain_only && ['running','warming_up'].includes(t.status))) {
      plain.checked = true;
    }
    return plain.checked ? state : {...state, targets:state.targets.filter(t => !t.plain_only)};
  }
  const {python, results} = fixture;
  const output = python ? 'Code' : 'Patch';
  const name = key => key[0].toUpperCase() + key.slice(1).replaceAll('_', ' ');
  let clock = 0;
  let samples = [], recording = [], busy = false, available = [];

  function warning(message) {
    $('diff-error').hidden = !message;
    $('diff-error').textContent = message;
  }

  function buttons() {
    $('start-btn').textContent = compare.checked ? 'Start selected (' + selected.size + ')' : 'Start all';
    $('start-btn').disabled = busy || !available.length || (compare.checked && !selected.size) || !$('repeats').validity.valid;
  }
  $('repeats').oninput = buttons;
  $('grid-body').addEventListener('change', event => {
    const input = event.target;
    if (!input.matches('.diff-select')) return;
    if (input.checked) selected.add(input.value);
    else selected.delete(input.value);
    buttons();
  });

  function update(state) {
    clock = state.clock;
    if (state.running) {
      const active = state.targets.find(t => t.status === 'running');
      const b = active?.benchmarks.find(b => b.status === 'running' && b.stream);
      if (b) {
        const s = b.stream;
        $('status').textContent += ` · ${b.name} · sample ${s.sample+1}/${b.trials_total} · ${activity(s)}`;
      }
    }
    busy = state.running || !!state.blocked_by;
    available = state.targets.map(t => t.uuid);
    for (const id of selected) {
      if (!available.includes(id)) selected.delete(id);
    }
    compare.disabled = plain.disabled = $('repeats').disabled = busy;
    $('stop-btn').disabled = !state.running;
    $('save').disabled = !state.targets.some(t => t.benchmarks.some(b => b.trials_done));
    buttons();
  }

  function query(sweep) {
    if (!$('repeats').reportValidity()) throw new Error('Invalid sample count');
    const params = new URLSearchParams({repeats:$('repeats').value});
    // Start all runs only the targets the operator saw on this page.
    if (sweep) {
      for (const id of compare.checked ? selected : available) params.append('target_uuid', id);
    }
    return '&' + params;
  }

  function checkbox(t, disabled) {
    if (!compare.checked) return '';
    return `<label><input type="checkbox" class="diff-select" value="${t.uuid}" aria-label="Select target ${t.index+1}"
      ${selected.has(t.uuid) ? 'checked' : ''} ${disabled ? 'disabled' : ''}> Select</label>`;
  }

  const chunkCount = n => n === 1 ? '1 chunk' : n + ' chunks';

  function streamCounts(s, separator) {
    // Older recordings only have character counts per channel.
    const counts = (chunks, chars) => Number.isFinite(chunks)
      ? `${chunkCount(chunks)} (${chars} chars)` : `${chars} chars`;
    return 'Streamed reasoning ' + counts(s.reasoning_chunks, s.reasoning_chars) +
      separator + output + ' ' + counts(s.content_chunks, s.content_chars);
  }

  function activity(s) {
    if (s.sandbox_started != null) return `Running Python · ${(clock-s.sandbox_started).toFixed(1)}s`;
    if (s.ttft == null) return `Waiting for first token · ${(clock-s.started).toFixed(1)}s / ${s.limit}s`;
    const idle = clock - s.last_output;
    if (idle >= 1) return `Last output ${idle.toFixed(1)}s ago`;
    return s.content_chars ? (python ? 'Writing Python' : 'Writing patch') : 'Reasoning';
  }

  function cell(b, uuid) {
    const s = b.stream;
    if (b.status === 'running' && s) {
      const waiting = s.ttft == null;
      const stalled = !waiting && clock - s.last_output >= 5;
      return `<div class="diff-progress${stalled ? ' err' : ''}"><strong>${activity(s)}</strong>
        ${waiting ? '' : `<br>First token ${s.ttft.toFixed(2)}s
          <br>${(clock-s.started).toFixed(1)}s · ${chunkCount(s.chunks)}
          <br>${streamCounts(s, '<br>')}`}</div>`;
    }
    if (!b.trials_done) return '';
    const timing = b.ttft == null ? '' :
      `<div class="diff-progress">${b.trials_done > 1 ? 'Avg first token' : 'First token'} ${b.ttft.toFixed(2)}s</div>`;
    const timeout = b.first_token_timeout ?
      `<div class="diff-progress err">${b.trials_done > 1 ? b.first_token_timeout + '× ' : ''}No token in ${fixture.firstTokenLimit}s</div>` : '';
    const sandbox = b.sandbox_runs ? `<br>Sandbox ${(b.sandbox_seconds/b.sandbox_runs).toFixed(2)}s` : '';
    const verdict = b.failures === b.trials_done ? 'Inspect error' : python ?
      `Ran ${b.valid}/${b.trials_done} · Edit ${b.edits}/${b.trials_done}${sandbox}` :
      `Valid ${b.valid}/${b.trials_done} · Edit ${b.edits}/${b.trials_done}<br>Git ${b.git_check}/${b.trials_done}`;
    return timing + timeout + `<button class="diff-view" data-target="${uuid}" data-case="${b.name}" title="Inspect samples">${verdict} ↗</button>`;
  }

  function patch(id, text) {
    const lines = text.replace(/\n$/, '').split('\n').map(line => {
      const span = document.createElement('span');
      span.className = line.startsWith('@@') ? 'hunk' : line.startsWith('+') ? 'add' : line.startsWith('-') ? 'del' : '';
      span.textContent = line || ' ';
      return span;
    });
    $(id).replaceChildren(...lines);
  }

  function label(row) {
    return [row.request.provider, row.model_display_name || row.request.model, row.target_label].filter(Boolean).join(' · ');
  }
  // Retired cases remain viewable from their saved prompt and expected file.
  const retired = key => python && (key === 'prefix' || key === 'append');
  function inspect() {
    const row = samples[Number($('sample').value || 0)];
    const task = retired(row?.case) ? {
      instruction: row.request.messages.find(m => m.role === 'user')?.content.split('\n')[0] || name(row.case),
      example: row.expected || ''
    } : cases[$('task').value];
    $('title').textContent = row ? label(row) : 'Preview';
    $('instruction').textContent = task.instruction;
    $('reason').hidden = !row;
    if (row) {
      const verdict = python ? (row.valid ? 'Program ran' : 'Program failed') :
        (row.valid ? 'Valid diff' : 'Invalid diff');
      const edit = row.valid && (row.correct ? 'Requested edit matches' : 'Different edit');
      const git = !python && (row.git_check ? 'Git accepted' : 'Git rejected');
      $('reason').textContent = row.error || [verdict, edit, git, row.reason].filter(Boolean).join(' · ');
      $('reason').className = (python ? row.correct : row.valid) ? 'pass' : 'fail';
    }
    $('left').textContent = row ? 'Model reply · ' + row.seconds.toFixed(2) + 's' :
      (python ? 'Numbered input · checklist.txt' : 'Original file · checklist.txt');
    if (Number.isFinite(row?.ttft)) $('left').textContent += ` · First token ${row.ttft.toFixed(3)}s`;
    if (Number.isFinite(row?.chunks)) {
      $('left').textContent += ` · ${chunkCount(row.chunks)} · ${streamCounts(row, ' · ')}`;
    }
    const reply = row ? row.reply || '(empty reply)' : task.source;
    const applied = row?.valid && typeof row.actual === 'string';
    if (python) {
      $('reply').textContent = reply;
      $('right').textContent = applied ? 'Edited file' : 'Expected file';
      if (Number.isFinite(row?.sandbox_seconds)) $('right').textContent += ` · Sandbox ${row.sandbox_seconds.toFixed(2)}s`;
      if (Number.isFinite(row?.total_seconds)) $('right').textContent += ` · Total ${row.total_seconds.toFixed(2)}s`;
      const file = applied ? row.actual : task.example;
      const trailing = file.match(/\n+$/)?.[0].length || 0;
      if (trailing > 1) $('right').textContent += ' · ' + (trailing - 1) + ' trailing blank lines';
      $('reference').textContent = file || '(empty file)';
    } else {
      patch('reply', reply);
      $('right').textContent = applied ? 'File after applying the diff' : 'Example diff · 3 lines of context';
      if (applied) $('reference').textContent = row.actual || '(empty file)';
      else patch('reference', task.example);
    }
    $('prompt').textContent = (row ? row.request.messages : task.messages).map(m => m.content).join('\n\n');
  }
  function show(key, rows) {
    samples = rows;
    $('task').hidden = retired(key);
    if (!retired(key)) $('task').value = key;
    $('sample').replaceChildren(...rows.map((r, i) => new Option('Sample ' + (i+1), i)));
    $('sample').hidden = rows.length < 2;
    inspect();
  }
  function preview() {
    $('saved').hidden = true;
    show($('task').value, []);
  }
  $('task').onchange = preview;
  $('sample').onchange = inspect;
  $('back').onclick = preview;
  preview();

  async function fetchRows(query = '') {
    const response = await fetch(results + query);
    if (!response.ok) throw new Error(response.statusText);
    const rows = await response.json();
    if (!rows.length) throw new Error('Results have changed. Refresh the page.');
    return rows;
  }
  $('grid-body').addEventListener('click', async event => {
    const btn = event.target.closest('.diff-view');
    if (!btn) return;
    const key = btn.dataset.case;
    try {
      const rows = await fetchRows('?target_uuid=' + btn.dataset.target + '&case=' + key);
      warning('');
      $('saved').hidden = true;
      show(key, rows);
      $('inspect').scrollIntoView({block:'start'});
    } catch (e) { warning(e.message); }
  });

  $('save').onclick = async () => {
    try {
      const rows = await fetchRows();
      const a = document.createElement('a');
      a.href = URL.createObjectURL(new Blob(rows.map(r => JSON.stringify(r) + '\n'), {type:'application/x-ndjson'}));
      a.download = (python ? 'python-substitution-' : 'unified-diff-') + Date.now() + '.jsonl';
      a.click();
      setTimeout(() => URL.revokeObjectURL(a.href), 5000);
    } catch (e) { warning(e.message); }
  };
  $('recording').onchange = () => {
    const row = recording[$('recording').value];
    show(row.case, [row]);
  };
  $('open').onclick = () => $('file').click();
  $('file').onchange = async () => {
    const file = $('file').files[0];
    if (!file) return;
    $('file').value = '';
    try {
      const rows = (await file.text()).trim().split(/\r?\n/).map(line => JSON.parse(line));
      const fields = python ? ['valid','correct'] : ['valid','git_check','correct'];
      if (!rows.every(r => (r.benchmark === 'python_substitution') === python &&
          (Object.hasOwn(cases,r.case) || retired(r.case)) && typeof r.request.model === 'string'
          && Array.isArray(r.request.messages) && r.request.messages.every(m => typeof m.content === 'string')
          && Number.isFinite(r.seconds) && (typeof r.error === 'string' ||
          (typeof r.reply === 'string' && fields.every(k => typeof r[k] === 'boolean'))))) throw new Error();
      recording = rows;
      $('recording').replaceChildren(...rows.map((r,i) => new Option((i+1) + '. ' + label(r) + ' · ' + name(r.case), i)));
      $('saved').hidden = false;
      $('recording').onchange();
      $('saved').scrollIntoView({block:'start'});
      warning('');
    } catch { warning(python ? 'Choose a Python substitution JSONL recording.' : 'Choose a unified diff JSONL recording.'); }
  };
  return {visibleState, onOptionsChanged, update, checkbox, cell, query};
})();
