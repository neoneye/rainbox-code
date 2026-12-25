// The page /settings/commander: the favorites of the Commander, and the
// languages its inspector colors.
//
// The list on the page is always what the server last answered: every change
// is sent first, and the answer, which carries the whole list, is drawn. A
// change that is refused leaves the list as it was and says why, in the
// dialog it came from or in the toast.
//
// The markup is in webapp/commander_settings_views.py and the JSON this talks
// to in webapp/commander_favorites_api.py and webapp/commander_languages_api.py.
(function () {
  'use strict';

  const API = '/settings/commander/api';

  // The favorites as the server last gave them: {id, name, path}, in order.
  let favorites = [];

  const byId = id => document.getElementById(id);
  const listElement = byId('cs-list');
  const menu = byId('cs-menu');
  const backdrop = byId('ui-modal-backdrop');

  // ---- talking to the server ----------------------------------------------

  // Sends one request and returns what the answer says. A refusal is thrown
  // as an Error whose message is the server's sentence.
  async function call(method, path, body) {
    const init = { method };
    if (body !== undefined) {
      init.headers = { 'Content-Type': 'application/json' };
      init.body = JSON.stringify(body);
    }
    let response;
    try {
      response = await fetch(API + path, init);
    } catch (error) {
      throw new Error('The server did not answer.');
    }
    let data = null;
    try { data = await response.json(); } catch (error) { /* an answer that is no JSON */ }
    if (!response.ok) throw new Error((data && data.error) || 'The server answered ' + response.status + '.');
    return data;
  }

  // Takes the list an answer carries, and draws it.
  function show(answer) {
    favorites = answer.favorites;
    render();
  }

  async function load() {
    try {
      show(await call('GET', '/favorites'));
    } catch (error) {
      toast(error.message);
    }
  }

  // ---- the toast -----------------------------------------------------------

  let toastTimer = null;
  function toast(text) {
    const element = byId('cs-toast');
    element.textContent = text;
    element.classList.add('show');
    clearTimeout(toastTimer);
    toastTimer = setTimeout(() => element.classList.remove('show'), 5000);
  }

  // ---- the list -----------------------------------------------------------

  // The key a favorite has in the Commander's wizard: 1 to 9 for the first
  // nine and 0 for the tenth, as the keys lie on the keyboard, and none after.
  function keyOf(index) {
    return index < 10 ? String((index + 1) % 10) : '';
  }

  function part(tag, className, text) {
    const element = document.createElement(tag);
    if (className) element.className = className;
    if (text !== undefined) element.textContent = text;
    return element;
  }

  function render() {
    listElement.replaceChildren(...favorites.map(rowOf));
    byId('cs-empty').hidden = favorites.length > 0;
  }

  function rowOf(favorite, index) {
    const row = part('li', 'cs-row');
    row.draggable = true;
    row.dataset.id = favorite.id;
    const grip = part('span', 'cs-grip', '\u283F');
    grip.setAttribute('aria-hidden', 'true');
    grip.title = 'Drag to move';
    const name = part('button', 'cs-name', favorite.name);
    name.type = 'button';
    name.title = 'Click to rename';
    name.addEventListener('click', () => openRename(favorite));
    const what = part('div', 'cs-what');
    what.append(name, part('span', 'cs-path', favorite.path));
    const kebab = part('button', 'cs-kebab');
    kebab.type = 'button';
    kebab.setAttribute('aria-label', 'Actions for ' + favorite.name);
    kebab.setAttribute('aria-haspopup', 'menu');
    kebab.addEventListener('click', event => {
      event.stopPropagation();
      openMenu(favorite, kebab.getBoundingClientRect());
    });
    row.append(grip, part('kbd', 'cs-key', keyOf(index)), what, kebab);
    row.addEventListener('dragstart', event => dragStarted(event, favorite.id));
    row.addEventListener('dragover', event => draggedOver(event, row));
    row.addEventListener('dragleave', () => clearDropMarks(row));
    row.addEventListener('drop', event => dropped(event, favorite.id));
    row.addEventListener('dragend', dragEnded);
    return row;
  }

  // ---- reordering ---------------------------------------------------------

  // The ids of the favorites, with the one called `moved` taken out and put
  // before or after the one called `target`.
  function orderWith(moved, target, after) {
    const ids = favorites.map(favorite => favorite.id).filter(id => id !== moved);
    const at = ids.indexOf(target);
    ids.splice(after ? at + 1 : at, 0, moved);
    return ids;
  }

  // Stores another order of the same favorites. The page says nothing when it
  // went well: the rows are where they were put.
  async function saveOrder(ids) {
    const unchanged = ids.every((id, index) => id === favorites[index].id);
    if (unchanged) return;
    try {
      show(await call('PUT', '/favorites/order', { ids }));
    } catch (error) {
      toast(error.message);
      load();
    }
  }

  // Moves a favorite one row up (-1) or down (1).
  function moveBy(favorite, step) {
    const ids = favorites.map(one => one.id);
    const from = ids.indexOf(favorite.id), to = from + step;
    if (to < 0 || to >= ids.length) return;
    ids.splice(from, 1);
    ids.splice(to, 0, favorite.id);
    saveOrder(ids);
  }

  // The id of the row that is dragged, or null.
  let dragged = null;

  function dragStarted(event, id) {
    dragged = id;
    event.dataTransfer.effectAllowed = 'move';
    // Firefox starts a drag only when it carries something.
    event.dataTransfer.setData('text/plain', id);
    event.currentTarget.classList.add('cs-dragged');
  }

  // Whether the pointer is in the lower half of a row: a row dropped there
  // lands after it.
  function inLowerHalf(event, row) {
    const box = row.getBoundingClientRect();
    return event.clientY > box.top + box.height / 2;
  }

  function clearDropMarks(row) {
    row.classList.remove('cs-drop-before', 'cs-drop-after');
  }

  function draggedOver(event, row) {
    if (dragged === null) return;   // something else is dragged over the page
    event.preventDefault();
    event.dataTransfer.dropEffect = 'move';
    const after = inLowerHalf(event, row);
    row.classList.toggle('cs-drop-before', !after);
    row.classList.toggle('cs-drop-after', after);
  }

  function dropped(event, targetId) {
    if (dragged === null) return;
    event.preventDefault();
    const moved = dragged, after = inLowerHalf(event, event.currentTarget);
    dragEnded();
    if (moved !== targetId) saveOrder(orderWith(moved, targetId, after));
  }

  function dragEnded() {
    dragged = null;
    listElement.querySelectorAll('.cs-row').forEach(row => {
      row.classList.remove('cs-dragged');
      clearDropMarks(row);
    });
  }

  // ---- the menu of a row --------------------------------------------------

  // Puts the menu near its button and inside the window: under the button
  // when it fits there, over it when it does not (notes/ui-kebab-menu.md).
  function placeMenu(anchorRect) {
    menu.hidden = false;
    const margin = 6;
    const left = Math.max(margin, Math.min(anchorRect.left, window.innerWidth - menu.offsetWidth - margin));
    let top = anchorRect.bottom + 4;
    if (top + menu.offsetHeight > window.innerHeight - margin) top = anchorRect.top - menu.offsetHeight - 4;
    menu.style.left = left + 'px';
    menu.style.top = Math.max(margin, top) + 'px';
  }

  function menuItem(label, act, options) {
    const item = part('button', 'item' + (options && options.danger ? ' danger' : ''), label);
    item.type = 'button';
    item.setAttribute('role', 'menuitem');
    item.disabled = !!(options && options.off);
    item.addEventListener('click', event => {
      event.stopPropagation();
      menu.hidden = true;
      act();
    });
    return item;
  }

  function openMenu(favorite, anchorRect) {
    const index = favorites.findIndex(one => one.id === favorite.id);
    menu.replaceChildren(
      menuItem('Rename', () => openRename(favorite)),
      menuItem('Change path', () => openChangePath(favorite)),
      menuItem('Move up', () => moveBy(favorite, -1), { off: index === 0 }),
      menuItem('Move down', () => moveBy(favorite, 1), { off: index === favorites.length - 1 }),
      menuItem('Remove', () => openRemove(favorite), { danger: true }));
    placeMenu(anchorRect);
  }

  document.addEventListener('click', () => { menu.hidden = true; });

  // ---- the dialogs --------------------------------------------------------

  // Each dialog: its element, whether the user has changed anything in it,
  // and what closing it clears. Esc and a click beside a dialog close it only
  // while nothing was changed; Cancel always does (notes/ui-modals.md).
  const dialogs = [];

  function dialog(id, isDirty, onClose) {
    const element = byId(id);
    const one = {
      element,
      isDirty,
      open() { backdrop.hidden = false; element.hidden = false; },
      close() { element.hidden = true; backdrop.hidden = true; if (onClose) onClose(); },
    };
    dialogs.push(one);
    return one;
  }

  const openDialog = () => dialogs.find(one => !one.element.hidden) || null;

  function dismissIfClean() {
    const open = openDialog();
    if (open && !open.isDirty()) open.close();
  }
  backdrop.addEventListener('click', dismissIfClean);
  document.addEventListener('keydown', event => {
    if (event.key !== 'Escape') return;
    if (!menu.hidden) menu.hidden = true;
    else dismissIfClean();
  });

  // Runs the request of a dialog's button: the button is off while it is
  // asked, a refusal is written into the dialog, and a success closes it.
  async function confirmWith(button, errorLine, request, whenDone) {
    button.disabled = true;
    errorLine.textContent = '';
    try {
      const answer = await request();
      whenDone(answer);
    } catch (error) {
      errorLine.textContent = error.message;
      button.disabled = false;
    }
  }

  // -- Add favorite

  const addPath = byId('cs-add-path'), addName = byId('cs-add-name');
  const addConfirm = byId('cs-add-confirm'), addErr = byId('cs-add-err');
  const addDialog = dialog('cs-add-modal', () => addPath.value !== '' || addName.value !== '');

  function openAdd() {
    addPath.value = '';
    addName.value = '';
    addErr.textContent = '';
    addConfirm.disabled = true;
    addDialog.open();
    addPath.focus();
  }

  function confirmAdd() {
    if (addConfirm.disabled) return;
    confirmWith(addConfirm, addErr,
      () => call('POST', '/favorites', { path: addPath.value, name: addName.value }),
      answer => {
        addDialog.close();
        show(answer);
        toast('Added ' + answer.favorites[answer.favorites.length - 1].name);
      });
  }

  byId('cs-add').addEventListener('click', openAdd);
  byId('cs-add-cancel').addEventListener('click', () => addDialog.close());
  addConfirm.addEventListener('click', confirmAdd);
  addPath.addEventListener('input', () => { addConfirm.disabled = addPath.value.trim() === ''; });
  [addPath, addName].forEach(field => field.addEventListener('keydown', event => {
    if (event.key === 'Enter') { event.preventDefault(); confirmAdd(); }
  }));

  // -- Rename, and Change path: one field, and a button that is off while the
  //    field is empty or holds what is stored.

  const textInput = byId('cs-text-input'), textConfirm = byId('cs-text-confirm'), textErr = byId('cs-text-err');
  // What the open dialog edits: {stored, save(text) -> request, done(answer, text)}.
  let textEdit = null;
  const textDialog = dialog('cs-text-modal',
    () => textEdit !== null && textInput.value !== textEdit.stored,
    () => { textEdit = null; });

  function openText(title, confirmLabel, edit) {
    textEdit = edit;
    byId('cs-text-title').textContent = title;
    textConfirm.textContent = confirmLabel;
    textConfirm.disabled = true;
    textErr.textContent = '';
    textInput.value = edit.stored;
    textDialog.open();
    textInput.focus();
    textInput.setSelectionRange(edit.stored.length, edit.stored.length);   // the caret at the end
  }

  function confirmText() {
    if (textConfirm.disabled || textEdit === null) return;
    const edit = textEdit, text = textInput.value.trim();
    confirmWith(textConfirm, textErr, () => edit.save(text), answer => {
      textDialog.close();
      show(answer);
      toast(edit.done(answer));
    });
  }

  byId('cs-text-cancel').addEventListener('click', () => textDialog.close());
  textConfirm.addEventListener('click', confirmText);
  textInput.addEventListener('input', () => {
    const text = textInput.value.trim();
    textConfirm.disabled = text === '' || textEdit === null || text === textEdit.stored;
  });
  textInput.addEventListener('keydown', event => {
    if (event.key === 'Enter') { event.preventDefault(); confirmText(); }
  });

  // The favorite with this id in an answer's list.
  const inAnswer = (answer, id) => answer.favorites.find(one => one.id === id);

  function openRename(favorite) {
    openText('Rename favorite', 'Rename', {
      stored: favorite.name,
      save: name => call('PUT', '/favorites/' + favorite.id, { name, path: favorite.path }),
      done: answer => 'Renamed to ' + inAnswer(answer, favorite.id).name,
    });
  }

  function openChangePath(favorite) {
    openText('Change the path of ' + favorite.name, 'Change', {
      stored: favorite.path,
      save: path => call('PUT', '/favorites/' + favorite.id, { name: favorite.name, path }),
      done: answer => favorite.name + ' is now ' + inAnswer(answer, favorite.id).path,
    });
  }

  // -- Remove

  let removing = null;   // the favorite the open dialog would remove
  const removeConfirm = byId('cs-remove-confirm');
  const removeDialog = dialog('cs-remove-modal', () => false, () => { removing = null; });

  function openRemove(favorite) {
    removing = favorite;
    byId('cs-remove-msg').textContent =
      'Remove ' + favorite.name + ' from the favorites? The directory ' + favorite.path + ' itself is not touched.';
    removeConfirm.disabled = false;
    removeDialog.open();
    removeConfirm.focus();
  }

  byId('cs-remove-cancel').addEventListener('click', () => removeDialog.close());
  removeConfirm.addEventListener('click', async () => {
    const favorite = removing;
    if (favorite === null) return;
    removeConfirm.disabled = true;
    try {
      const answer = await call('DELETE', '/favorites/' + favorite.id);
      removeDialog.close();
      show(answer);
      toast('Removed ' + favorite.name);
    } catch (error) {
      removeDialog.close();
      toast(error.message);
      load();
    }
  });

  // -- Import from the file manager

  const importList = byId('cs-import-list'), importMsg = byId('cs-import-msg');
  const importConfirm = byId('cs-import-confirm'), importErr = byId('cs-import-err');
  // What the file manager has, as the server gave it: {name, path, kept}, and
  // for each one that can be imported its checkbox. One that is a favorite
  // already (`kept`) has none.
  let offered = [];
  let importAsked = 0;   // counts the askings, so that a late answer is dropped
  const importDialog = dialog('cs-import-modal',
    // Every favorite that can be imported is checked as the dialog opens.
    () => offered.some(one => one.box && !one.box.checked),
    () => { offered = []; importAsked++; });

  const checkedOnes = () => offered.filter(one => one.box && one.box.checked);

  function importCountChanged() {
    const count = checkedOnes().length;
    importConfirm.textContent = count ? 'Import ' + count : 'Import';
    importConfirm.disabled = count === 0;
  }

  function importRow(one) {
    const row = part('label', one.kept ? 'kept' : '');
    const box = part('input');
    box.type = 'checkbox';
    box.checked = !one.kept;
    box.disabled = one.kept;
    box.addEventListener('change', importCountChanged);
    if (!one.kept) one.box = box;
    const path = part('span', 'p', one.kept ? one.path + '  (a favorite already)' : one.path);
    path.title = one.path;
    row.append(box, part('span', 'n', one.name), path);
    return row;
  }

  async function openImport() {
    const asked = ++importAsked;
    offered = [];
    importList.replaceChildren();
    importErr.textContent = '';
    importMsg.textContent = 'Asking for the favorites \u2026';
    byId('cs-import-all').hidden = true;
    importCountChanged();
    importDialog.open();
    let answer;
    try {
      answer = await call('GET', '/system-favorites');
    } catch (error) {
      if (asked !== importAsked) return;
      importMsg.textContent = error.message;
      return;
    }
    if (asked !== importAsked) return;   // the dialog was closed meanwhile
    if (answer.error) { importMsg.textContent = answer.error; return; }
    offered = answer.items;
    const fresh = offered.filter(one => !one.kept).length;
    if (offered.length === 0) importMsg.textContent = answer.source + ' has no directories among its favorites.';
    else if (fresh === 0) importMsg.textContent = 'Every favorite of ' + answer.source + ' is a favorite here already.';
    else importMsg.textContent = 'The checked directories are added at the end of the list.';
    importList.replaceChildren(...offered.map(importRow));
    byId('cs-import-all').hidden = fresh === 0;
    importCountChanged();
  }

  function checkAll(checked) {
    offered.forEach(one => { if (one.box) one.box.checked = checked; });
    importCountChanged();
  }

  function confirmImport() {
    const items = checkedOnes().map(one => ({ name: one.name, path: one.path }));
    confirmWith(importConfirm, importErr, () => call('POST', '/favorites/import', { items }), answer => {
      importDialog.close();
      show(answer);
      toast('Imported ' + answer.added + (answer.added === 1 ? ' favorite' : ' favorites'));
    });
  }

  const importButton = byId('cs-import');   // absent where there is nothing to import from
  if (importButton) importButton.addEventListener('click', openImport);
  byId('cs-import-cancel').addEventListener('click', () => importDialog.close());
  byId('cs-import-every').addEventListener('click', () => checkAll(true));
  byId('cs-import-none').addEventListener('click', () => checkAll(false));
  importConfirm.addEventListener('click', confirmImport);

  // ---- the languages ------------------------------------------------------

  // A checkbox for each language, with the files it is told by. A click is
  // stored at once; one that is refused is taken back.
  function languageRow(language) {
    const row = part('label');
    const box = part('input');
    box.type = 'checkbox';
    box.checked = language.on;
    box.addEventListener('change', async () => {
      box.disabled = true;
      try {
        await call('PUT', '/languages/' + encodeURIComponent(language.id), { on: box.checked });
      } catch (error) {
        box.checked = !box.checked;
        toast(error.message);
      }
      box.disabled = false;
    });
    const files = part('span', 'f', language.files.join(' '));
    files.title = files.textContent;
    row.append(box, part('span', 'n', language.name), files);
    return row;
  }

  async function loadLanguages() {
    try {
      const answer = await call('GET', '/languages');
      byId('cs-languages').replaceChildren(...answer.languages.map(languageRow));
    } catch (error) {
      toast(error.message);
    }
  }

  load();
  loadLanguages();
})();
