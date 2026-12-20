// A seed is a starting recipe. Manual edits stay local until another recipe is applied.
const field = id => document.getElementById(id);
export const randomSeed = () => Math.floor(Math.random() * 1_000_000);

export function initialSeed() {
  if (location.hash === '#reference') return null;
  const match = /^#seed=(\d{1,6})$/.exec(location.hash);
  return match ? Number(match[1]) : randomSeed();
}

export function bindSeed({on, regenerate, active}) {
  const seed = field('seed');
  const status = field('seedStatus');
  seed.value = active ?? '';
  seed.placeholder = '0 - 999999';
  status.textContent = active === null ? 'Blender original' : 'Base seed ' + active;
  function apply() {
    if (!seed.value || !seed.reportValidity()) {
      status.textContent = 'Choose 0 to 999999';
      return;
    }
    regenerate(seed.valueAsNumber);
  }
  on(field('applySeed'),'click',apply);
  on(seed,'keydown',event => {if (event.key === 'Enter') apply();});
  on(field('randomSeed'),'click',() => {
    const next = randomSeed();
    regenerate(next === active ? (next + 1) % 1_000_000 : next);
  });
  on(field('reference'),'click',() => regenerate(null));
}
