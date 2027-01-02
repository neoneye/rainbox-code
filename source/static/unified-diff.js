(() => {
  const $ = id => document.getElementById(id);
  const fixture = JSON.parse($('fixture').textContent);
  const cases = fixture.cases;
  let live = {rows: []}, opened = null, selected = null, waiting = false, connected = false;
  const calls = n => n + (n === 1 ? ' call' : ' calls');
  const models = () => [...$('models').querySelectorAll('input:checked')].map(el => el.value);
  const tasks = () => cases.filter(c => !$('cases').value || c.name === $('cases').value);
  const name = key => key[0].toUpperCase() + key.slice(1).replaceAll('_', ' ');
  const keys = ['valid', 'git_check', 'correct'];

  function node(tag, text, cls = '') {
    const el = document.createElement(tag);
    el.className = cls;
    el.textContent = text;
    return el;
  }
  function warning(message) {
    $('error').hidden = !message;
    $('error').textContent = message;
  }
  async function api(path, data) {
    const res = await fetch('/benchmark_unified_diff/' + path, data ? {
      method:'POST', headers:{'Content-Type':'application/json'}, body:JSON.stringify(data)
    } : {});
    const result = await res.json();
    if (!res.ok) throw new Error(result.error || res.statusText);
    return result;
  }

  function controls() {
    const chosen = models(), count = chosen.length * tasks().length * Number($('repeats').value);
    const busy = waiting || live.running;
    $('chosen').textContent = chosen.length === 1 ? chosen[0] : chosen.length ? chosen.length + ' models' : 'Choose models';
    $('start').disabled = !!(busy || live.blocked_by || !connected || !count || !$('repeats').validity.valid);
    $('start').textContent = count && $('repeats').validity.valid ? 'Start · ' + calls(count) : 'Start';
    $('stop').disabled = !live.running || waiting;
    $('open').disabled = !!busy;
    $('back').hidden = !opened;
    $('save').disabled = !(opened || live).rows.length;
    for (const el of document.querySelectorAll('.ud .controls input, .ud .controls select')) el.disabled = !!busy;
    const state = opened || live;
    const seconds = state.until ? ' · ' + Math.max(0, Math.ceil(state.until - Date.now()/1000)) + 's' : '';
    $('status').textContent = live.blocked_by ? live.blocked_by + ' is running' : (state.status || 'Connecting…') + seconds;
    $('count').textContent = state.total ? state.rows.length + ' / ' + calls(state.total) : 'Local Ollama';
    $('progress').max = state.total || 1;
    $('progress').value = state.rows.length;
  }

  function patch(id, text) {
    const lines = text.replace(/\n$/, '').split('\n').map(line => {
      const cls = line.startsWith('@@') ? 'hunk' : line.startsWith('+') ? 'add' : line.startsWith('-') ? 'del' : '';
      return node('span', line || ' ', cls);
    });
    $(id).replaceChildren(...lines);
  }

  function inspect() {
    const {task, model, rows} = selected;
    const row = rows[Number($('sample').value || 0)];
    $('title').textContent = name(task.name) + (model ? ' · ' + model : '');
    $('instruction').textContent = task.instruction;
    const reason = row && (row.error || row.reason || (row.correct ? 'Exact match' : 'Valid patch, different edit'));
    $('reason').hidden = !reason;
    $('reason').className = row?.correct ? 'pass' : 'fail';
    $('reason').textContent = reason || '';
    $('left').textContent = row ? 'Model reply · ' + row.seconds.toFixed(2) + 's' : 'Original file · checklist.txt';
    patch('reply', row ? row.reply || '(empty reply)' : fixture.source);
    patch('reference', task.example);
    $('prompt').textContent = row ? row.request.messages.map(m => m.content).join('\n\n')
      : [fixture.system, task.instruction, fixture.source].join('\n\n');
  }

  function select(group) {
    const same = selected?.task === group.task && selected.model === group.model;
    const sample = same ? $('sample').value : '';
    selected = group;
    for (const btn of $('results').querySelectorAll('button')) {
      btn.setAttribute('aria-pressed', btn === group.button);
    }
    $('sample').replaceChildren(...group.rows.map((r, i) => new Option('Sample ' + (i+1), i)));
    $('sample').hidden = group.rows.length < 2;
    if (sample && group.rows[sample]) $('sample').value = sample;
    inspect();
  }

  function scores(tr, rows) {
    for (const key of keys) {
      const n = rows.filter(r => r[key]).length;
      const text = !rows.length ? '—' : rows.length > 1 ? n + '/' + rows.length : rows[0].error ? 'Error' : n ? 'Pass' : 'Fail';
      tr.append(node('td', text, !rows.length ? 'muted' : !n ? 'fail' : n === rows.length ? 'pass' : 'mixed'));
    }
    const mean = rows.reduce((acc,r) => acc + r.seconds, 0) / rows.length;
    tr.append(node('td', rows.length ? mean.toFixed(2) + 's' : '—'));
  }

  function render() {
    controls();
    const state = opened || live;
    const groups = [];
    $('results').replaceChildren();
    for (const model of state.models || ['']) {
      const rows = state.rows.filter(r => r.request.model === model);
      const table = node('table', ''), head = table.createTHead().insertRow();
      for (const title of [model || 'Case', 'Difficulty', 'Strict', 'Git', 'Exact', 'Avg. time']) head.append(node('th',title));
      const body = table.createTBody();
      for (const task of cases) {
        if (state.cases ? !state.cases.includes(task.name) : !tasks().includes(task)) continue;
        const samples = rows.filter(r => r.case === task.name);
        const tr = body.insertRow(), button = node('button',name(task.name));
        const group = {task, model, rows:samples, button};
        button.onclick = () => select(group);
        tr.insertCell().append(button);
        tr.append(node('td',name(task.difficulty),'muted'));
        scores(tr,samples);
        groups.push(group);
      }
      if (rows.length) {
        const footer = table.createTFoot().insertRow();
        const errors = rows.filter(r => r.error).length;
        footer.insertCell().textContent = 'Total';
        footer.insertCell().textContent = errors ? errors + (errors === 1 ? ' error' : ' errors') : calls(rows.length);
        scores(footer, rows);
      }
      const wrap = node('div','','table-wrap');
      wrap.append(table);
      $('results').append(wrap);
    }
    select(groups.find(g => g.model === selected?.model && g.task === selected.task) || groups[0]);
  }

  let timer, revision = 0;
  async function refresh() {
    clearTimeout(timer);
    const version = ++revision;
    try {
      const next = await api('state?run=' + (live.run || '') + '&after=' + live.rows.length);
      if (version !== revision) return;
      const changed = !connected || next.run !== live.run || next.rows.length;
      if (next.run && next.run !== live.run) {
        $('cases').value = next.cases.length === 1 ? next.cases[0] : '';
        $('repeats').value = next.repeats;
        for (const box of $('models').querySelectorAll('input')) box.checked = next.models.includes(box.value);
      }
      connected = true;
      live = {...next, rows:live.rows.slice(0,next.offset).concat(next.rows)};
      if (live.running) opened = null;
      if (live.error && !opened) warning(live.error);
      if (changed) render(); else controls();
    } catch (e) {
      if (version !== revision) return;
      connected = false;
      warning('Cannot load results. ' + e.message);
      controls();
    }
    timer = setTimeout(refresh, live.running || live.blocked_by || !connected ? 800 : 5000);
  }

  async function action(path, data) {
    waiting = true;
    controls();
    warning('');
    try {
      await api(path,data);
      opened = null;
      $('picker').open = false;
      await refresh();
    } catch (e) { warning(e.message); }
    finally { waiting = false; controls(); }
  }
  $('start').onclick = () => action('start', {models:models(), case:$('cases').value || null, repeats:Number($('repeats').value)});
  $('stop').onclick = () => action('stop', {run:live.run});
  $('repeats').oninput = controls;
  $('models').onchange = controls;
  document.addEventListener('click', event => {
    if (!$('picker').contains(event.target)) $('picker').open = false;
  });
  $('picker').onkeydown = event => {
    if (event.key === 'Escape') $('picker').open = false;
  };
  $('back').onclick = () => { opened = null; render(); };
  $('cases').onchange = render;
  $('sample').onchange = inspect;

  $('save').onclick = () => {
    const rows = (opened || live).rows;
    const a = document.createElement('a');
    a.href = URL.createObjectURL(new Blob(rows.map(r => JSON.stringify(r) + '\n'), {type:'application/x-ndjson'}));
    a.download = 'unified-diff-' + Date.now() + '.jsonl';
    a.click();
    setTimeout(() => URL.revokeObjectURL(a.href), 5000);
  };
  $('open').onclick = () => $('file').click();
  $('file').onchange = async () => {
    const file = $('file').files[0];
    if (!file) return;
    $('file').value = '';
    try {
      const rows = (await file.text()).trim().split(/\r?\n/).map(line => JSON.parse(line));
      if (!rows.every(r => cases.some(c => c.name === r.case) && typeof r.request.model === 'string'
          && Array.isArray(r.request.messages) && r.request.messages.every(m => typeof m.content === 'string')
          && Number.isFinite(r.seconds) && (typeof r.error === 'string' ||
          (typeof r.reply === 'string' && keys.every(k => typeof r[k] === 'boolean'))))) throw new Error();
      opened = {rows, models:[...new Set(rows.map(r => r.request.model))], total:rows.length,
                cases:rows.map(r => r.case), status:'Saved run · ' + file.name};
      warning('');
      render();
    } catch { warning('Choose a unified diff JSONL recording.'); }
  };

  api('models').then(({models}) => {
    if (!models.length) warning('No local text models found. Install one in Ollama, then reload.');
    for (const model of models) {
      const label = node('label',model), box = document.createElement('input');
      box.type = 'checkbox';
      box.value = model;
      box.checked = live.models ? live.models.includes(model) : model === (models.includes(fixture.model) ? fixture.model : models[0]);
      label.prepend(box);
      $('models').append(label);
    }
    controls();
  }).catch(e => warning(e.message));
  refresh();
})();
