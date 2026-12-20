// Browser entry point. The editor and all model operations live in Rust.
import init, {start_studio} from './pkg/human_host.js';

try {
  await init();
  start_studio();
} catch (error) {
  console.error(error);
  document.getElementById('entryStatus').textContent = 'Unable to start the Rust editor. Check the studio installation.';
}
