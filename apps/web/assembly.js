// Browser entry point. The editor and all model operations live in Rust.
try {
  const {default: init, start_studio} = await import('./pkg/human_host.js');
  await init();
  await start_studio();
} catch (error) {
  console.error(error);
  document.getElementById('studio').hidden = true;
  document.getElementById('loading').hidden = false;
  document.getElementById('progress').hidden = true;
  const status = document.getElementById('entryStatus');
  status.className = 'error';
  status.textContent = 'Studio could not start. Open the local address printed by human-studio-server. ' +
    'A source checkout needs a built Studio package and model files.';
}
