// The server owns the search. Changing the selected card never pauses it.
(() => {
  const $ = id => document.getElementById(id);
  const goals = JSON.parse($('goals').textContent);
  const names = {open:'Open', explicit:'Explicit', opinion:'Opinion', five_whys:'Five whys',
    next_level:'Next level', generalize:'Vague', deduplicate:'Dedup', tiny:'Tiny edit',
    hybrid:'Hybrid', repair:'Repair', improve:'Improve', wild:'Wild'};
  const starts = Object.keys(names).slice(0, 5);
  let state = {}, selected = null, pending = false, requestId = 0, detailsId = 0;
  const running = () => ['running','stopping'].includes(state.status);
  const demo = () => $('demo').value;
  const current = () => state.demo === demo();
  const element = (tag, text) => {
    const node = document.createElement(tag);
    if (text != null) node.textContent = text;
    return node;
  };
  function warning(text) {
    $('warning').textContent = text;
    $('warning').hidden = !text;
  }

  function draw() {
    const graph = $('graph');
    const cards = current() ? state.cards : [];
    const layers = current() && state.layers.length ? state.layers :
      [{generation:1, ids:[], top:[], scores:{}, counts:{}}];
    const count = Math.max(5, ...layers.map(g => g.ids.length));
    const available = $('viewport').clientWidth;
    const pitch = Math.max(68,Math.min(98,Math.floor((available-24)/count)));
    const width = Math.max(available, count * pitch + 24);
    graph.classList.toggle('compact',pitch < 86);
    const mid = width / 2;
    const active = running() ? Number(/^n(\d+)\//.exec(state.activity)?.[1]) : null;
    const fragment = document.createDocumentFragment();
    const lines = document.createElementNS('http://www.w3.org/2000/svg','svg');
    fragment.append(lines);
    function edge(start, end, color, dashed) {
      const path = document.createElementNS(lines.namespaceURI, 'path');
      const turn = Math.max(start.y, end.y-66);
      const bend = (turn + end.y) / 2;
      path.setAttribute('d', 'M'+start.x+' '+start.y+' V'+turn+' C'+start.x+' '+bend+' '+end.x+' '+bend+' '+end.x+' '+end.y);
      path.setAttribute('stroke',color);
      path.setAttribute('stroke-width',2);
      path.setAttribute('fill','none');
      if (dashed) path.setAttribute('stroke-dasharray','5 4');
      lines.append(path);
    }

    let y = 46, prev = new Map([[0,{x:mid, y:6}]]);
    for (const layer of layers) {
      const g = layer.generation;
      const ids = g === 1 ? [1,2,3,4,5] : layer.ids.slice();
      const anchors = id => {
        const card = cards[id];
        if (!card) return [0];
        if (card.generation < g) return [id];
        return card.follow != null ? cards[card.follow].parents : card.parents;
      };
      const center = id => anchors(id).reduce((x,p) => x + prev.get(p).x,0) / anchors(id).length;
      ids.sort((a,b) => center(a)-center(b) || a-b);
      const label = element('div','G'+g+(layer.complete ? ' ✓' : ''));
      label.className = 'row';
      Object.assign(label.style,{top:(y-36)+'px',left:'14px'});
      fragment.append(label);
      const next = new Map();
      const hasFollow = id => cards[id]?.generation === g && cards[id].follow != null;
      ids.forEach((id,j) => {
        const card = cards[id], carried = card?.generation < g;
        const x = mid + (j-(ids.length-1)/2)*pitch;
        const top = y + (hasFollow(id) ? 90 : 0);
        const parents = carried ? [id] : card?.parents || [0];
        const pair = parents.length === 2;
        for (const p of parents) {
          const start = cards[p]?.generation === g ? next.get(p) : prev.get(p);
          edge(start,{x,y:top}, !card ? '#aab4bf' : carried ? '#83919d' :
            hasFollow(id) && card.follow === p ? '#9857bf' : pair ? '#138675' : '#bd8850',carried || !card);
        }
        next.set(id,{x,y:top+76});
        const btn = element('button');
        const elite = layer.top.includes(id);
        const score = layer.scores[id];
        const mark = score == null ? (card ? (layer.counts[id] || 0)+' of 3' : 'Waiting') :
          score + (demo() === 'psychology' ? '/30' : '/3 right');
        btn.className = !card ? 'waiting' : elite ? 'elite' : pair ? 'pair' : '';
        if (active === id && layer === layers.at(-1)) btn.classList.add('active');
        Object.assign(btn.style,{left:(x-pitch/2+5)+'px', width:(pitch-10)+'px', top:top+'px'});
        btn.disabled = !card;
        btn.dataset.id = id;
        btn.title = card?.prompt || 'Awaiting the writer';
        btn.setAttribute('aria-pressed',selected === id);
        btn.append(element('b','#'+id),element('small',carried ? 'Kept' : names[card?.move || starts[j]]),element('small',mark));
        btn.onclick = () => choose(id);
        fragment.append(btn);
      });
      prev = next;
      y += 136 + (ids.some(hasFollow) ? 90 : 0);
    }
    const focused = graph.contains(document.activeElement) && document.activeElement.dataset.id;
    graph.style.width = width+'px';
    graph.style.height = (y-46)+'px';
    graph.replaceChildren(fragment);
    if (focused) graph.querySelector('[data-id="'+focused+'"]')?.focus({preventScroll:true});
    const target = graph.querySelector('.active');
    if (target && selected == null) {
      const view = $('viewport');
      view.scrollLeft = target.offsetLeft + target.offsetWidth/2 - view.clientWidth/2;
      view.scrollTop = target.offsetTop + 100 - view.clientHeight;
    }
  }

  function choose(id) {
    selected = selected === id ? null : id;
    draw();
    inspect(true);
  }

  function leaders() {
    const strip = $('leaders');
    strip.replaceChildren();
    const layer = current() && state.layers.at(-1);
    if (!layer || !layer.top.length) return;
    strip.append(element('strong','G'+layer.generation+(layer.complete ? ' · Selected' : ' · Leading')));
    for (const id of layer.top) {
      const button = element('button','#'+id+' · '+layer.scores[id]+(demo()==='psychology' ? '/30' : '/3'));
      button.onclick = () => choose(id);
      strip.append(button);
    }
  }

  function fold(title, content) {
    const box = element('details');
    box.append(element('summary',title), ...content);
    return box;
  }
  async function inspect(scroll = false) {
    const id = ++detailsId, panel = $('detail');
    if (selected == null) {
      panel.dataset.key = '';
      panel.textContent = 'Select a card to inspect its system prompt, inputs, answers and grading.';
      return;
    }
    try {
      const response = await fetch('/benchmark_prompts/run/'+state.run+'/'+selected);
      if (!response.ok) throw Error('This candidate is unavailable.');
      const {node,calls} = await response.json();
      if (id !== detailsId) return;
      const content = document.createDocumentFragment();
      content.append(element('h2','#'+selected+' · '+names[node.move]+' from '+node.parents.map(p=>'#'+p).join(' + ')),
                     element('p',node.prompt));
      if (node.change) content.append(element('p',node.change));
      if (node.kpi_actions?.selected) content.append(element('p','Selected KPI action · '+node.kpi_actions.selected));
      for (const [p,test] of Object.entries(node.tests)) {
        const worker = calls.find(c=>c.label.includes('/p'+p+'/worker'));
        const title = demo() === 'psychology' ? test.total+'/30' :
          (test.valid ? test.total ? 'Correct' : 'Incorrect' : 'Invalid')+' · expected '+(test.expected?'excessive':'not excessive');
        content.append(fold('Input '+p+' · '+title, [
          element('pre',worker.body.messages[1].content),element('p',test.answer),
          element('pre',JSON.stringify(test.ratings,null,2))
        ]));
      }
      const trace = fold('Model calls · '+calls.length,calls.map(c=>fold(
        c.label+' · '+c.seconds.toFixed(1)+' s · '+c.reason,
        [element('pre',JSON.stringify(c.body,null,2)),element('pre',c.response)])));
      content.append(trace);
      // Keep an expanded trace readable while other prompts continue.
      const key = state.run+'/'+selected+'/'+calls.length+'/'+Object.keys(node.tests).length;
      if (!scroll && key === panel.dataset.key) return;
      if (!scroll) {
        const open = new Set([...panel.querySelectorAll('details[open]')].map(b=>b.firstChild.textContent.split(' · ')[0]));
        for (const box of content.querySelectorAll('details')) {
          box.open = open.has(box.firstChild.textContent.split(' · ')[0]);
        }
      }
      panel.dataset.key = key;
      panel.replaceChildren(content);
      if (scroll) panel.scrollIntoView({block:'nearest'});
    } catch (e) {
      if (id === detailsId) panel.textContent = e.message;
    }
  }

  function status() {
    const cooling = Math.ceil(state.cooling_until - Date.now()/1000);
    const phase = {idle:'Ready',running:'Running',stopping:'Stopping…',stopped:'Stopped',
      finished:state.end === 'nodes' ? 'Node limit reached' : 'Budget reached',error:'Run failed'};
    $('phase').textContent = current() ? phase[state.status] : 'Ready';
    $('event').textContent = state.blocked_by ? 'Waiting for '+state.blocked_by+' to release the benchmark slot' :
      state.status === 'stopping' ? 'Cancelling the active request' :
      !running() ? '' : cooling > 0 ? 'Cooling down · '+cooling+' s' :
      state.activity.replace(/^n(\d+)\//,'#$1 · ').replaceAll('/',' · ');
  }
  function controls() {
    const busy = pending || running() || !state.status || Boolean(state.blocked_by);
    $('start').disabled = $('demo').disabled = $('budget').disabled = busy;
    $('start').textContent = state.run ? 'New search' : 'Start search';
    $('resume').hidden = busy || !current() || !state.calls || state.end === 'nodes';
    $('stop').disabled = pending || state.status !== 'running';
    $('download').hidden = !state.run;
    $('download').href = '/benchmark_prompts/run/'+state.run;
  }
  function render() {
    status();
    controls();
    const calls = current() ? state.calls : 0;
    const limit = current() ? state.limit : $('budget').value;
    $('count').textContent = calls+' / '+limit+' calls';
    $('progress').max = limit;
    $('progress').value = calls;
    $('goal').textContent = goals[demo()];
    $('method').textContent = (demo()==='psychology' ?
      'Gemma grades three passages. The weakest counts twice. D3 breaks consequential ties.' :
      'Three labeled examples per prompt. Python checks the verdict. Equal scores favor shorter prompts.') +
      ' Navy cards are provisional until the generation closes. Continue adds the selected call budget.';
    draw();
    leaders();
    inspect();
  }
  async function update(action) {
    if (!action && pending) return;
    const id = ++requestId;
    if (action) {
      pending = true;
      controls();
    }
    try {
      const path = action || 'state?revision='+state.revision+'&run='+state.run;
      const options = action ? {method:'POST', headers:{'Content-Type':'application/json'},
        body: JSON.stringify({demo:demo(), limit:$('budget').valueAsNumber, run:state.run})} : {};
      const response = await fetch('/benchmark_prompts/'+path,options);
      if (id !== requestId) return;
      if (response.status === 204) return;
      if (!response.ok) throw Error((await response.json()).error || 'Request failed');
      const next = await response.json();
      if (next.run !== state.run) {
        selected = null;
        if (next.demo) $('demo').value = next.demo;
      }
      state = next;
      warning(current() && state.error);
      render();
    } catch (e) {
      if (id === requestId) warning(e.message);
    } finally {
      if (action) { pending = false; controls(); }
    }
  }
  $('demo').onchange = () => { selected = null; warning(current() && state.error); render(); };
  $('budget').oninput = () => { if (!current()) render(); };
  $('start').onclick = () => {
    if ($('budget').reportValidity() && (!state.calls || confirm('Replace this run? Save it first if you need its trace.'))) update('start');
  };
  $('resume').onclick = () => { if ($('budget').reportValidity()) update('continue'); };
  $('stop').onclick = () => update('stop');
  new ResizeObserver(() => { if (state.status) draw(); }).observe($('viewport'));
  setInterval(() => { if (running()) status(); }, 500);
  setInterval(() => update(), 1000);
  update();
})();
