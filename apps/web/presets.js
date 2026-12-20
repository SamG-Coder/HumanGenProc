const featured = [12, 22, 32, 16, 26, 30];
const levels = Array.from({length: 21}, (_, i) => 12 + i);
const order = [...featured, ...levels.filter(n => !featured.includes(n))];
const previews = new Map();

// Keep previews in memory across assembly changes, never in persistent storage.
async function fetchPreview(level) {
  const response = await fetch('./local/presets/' + level + '.png', {
    headers: {'X-Assembly-Intent': 'accepted'}, cache: 'no-store', redirect: 'error',
  });
  if (!response.ok) throw new Error('Missing preview');
  const blob = await response.blob();
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(reader.result);
    reader.onerror = reject;
    reader.readAsDataURL(blob);
  });
}

async function preview(node, level) {
  try {
    if (!previews.has(level)) previews.set(level, fetchPreview(level));
    const image = new Image();
    image.alt = '';
    image.src = await previews.get(level);
    await image.decode();
    node.replaceChildren(image);
  } catch {
    previews.delete(level);
    node.textContent = 'No preview';
  }
}

export function bindPresets({on, state, load, available, original}) {
  const library = document.getElementById('library');
  const scroll = library.scrollTop;
  const previous = library.querySelector('select')?.value;
  const query = library.querySelector('input')?.value;
  const list = library.querySelector('#malePresets')?.classList.contains('asList');
  library.setAttribute('aria-label', 'Male presets');
  library.innerHTML = `
    <div class="dock"><strong>Male presets</strong><small role="status"></small></div>
    <p>One skeleton · 173.34 cm at rest</p>
    <label class="presetSearch">
      <svg viewBox="0 0 24 24" aria-hidden="true"><circle cx="10" cy="10" r="7"/><path d="m15 15 6 6"/></svg>
      <input type="search" aria-label="Filter male presets" placeholder="Search body fat %, e.g. 24">
    </label>
    <select aria-label="Sort presets">
      <option value="default">Library order</option>
      <option value="asc">Body fat · low to high</option>
      <option value="desc">Body fat · high to low</option>
    </select>
    <div class="presetViews" role="group" aria-label="Preset layout">
      <button type="button"><svg viewBox="0 0 24 24" aria-hidden="true"><path d="M3 3h7v7H3zM14 3h7v7h-7zM3 14h7v7H3zM14 14h7v7h-7z"/></svg>Grid</button>
      <button type="button"><svg viewBox="0 0 24 24" aria-hidden="true"><path d="M4 5h1m4 0h11M4 12h1m4 0h11M4 19h1m4 0h11"/></svg>List</button>
    </div>
    <div id="malePresets"></div>
    <p hidden>No matches. Try a value from 12 to 32.</p>`;
  const search = library.querySelector('input');
  const sort = library.querySelector('select');
  const [gridButton, listButton] = library.querySelectorAll('button');
  const gallery = library.querySelector('#malePresets');
  const count = library.querySelector('small');
  sort.value = previous || 'default';
  search.value = query || '';

  const cards = new Map();
  for (const level of order) {
    const key = level === 12 ? '' : 'fat/' + level;
    const card = document.createElement('button');
    card.type = 'button';
    card.disabled = !available.has(key);
    card.setAttribute('aria-pressed', String(original && state === key));
    const title = level + '% body fat';
    card.title = title + (level === 12 ? ' · Blender reference' : ' · Blender rest pose');
    const frame = document.createElement('span');
    frame.textContent = card.disabled ? 'Unavailable' : 'Loading…';
    card.append(frame, title);
    if (!card.disabled) {
      preview(frame, level);
      on(card, 'click', () => load(key));
    }
    cards.set(level, card);
  }

  function filter() {
    const terms = search.value.trim().toLowerCase().split(/\s+/);
    let visible = 0;
    for (const card of cards.values()) {
      card.hidden = !terms.every(term => card.title.toLowerCase().includes(term));
      if (!card.hidden) visible++;
    }
    count.textContent = visible === cards.size ? String(visible) : visible + ' / ' + cards.size;
    gallery.nextElementSibling.hidden = visible > 0;
  }
  function arrange() {
    const sorted = sort.value === 'default' ? order : sort.value === 'asc' ? levels : [...levels].reverse();
    gallery.replaceChildren(...sorted.map(n => cards.get(n)));
  }
  function layout(asList) {
    gallery.classList.toggle('asList', asList);
    gridButton.setAttribute('aria-pressed', String(!asList));
    listButton.setAttribute('aria-pressed', String(asList));
  }
  on(search, 'input', filter);
  on(sort, 'change', arrange);
  on(gridButton, 'click', () => layout(false));
  on(listButton, 'click', () => layout(true));
  layout(Boolean(list));
  arrange();
  filter();
  library.scrollTop = scroll;
}
