// Load the static Rust host only on a WebGPU origin. Keep the retry action
// available when boot fails before WASM or during a subsequent asset load.
const status = document.getElementById('entryStatus');
document.getElementById('retryStudio').addEventListener('click', () => location.reload());

if (!window.isSecureContext || !navigator.gpu) {
  status.className = 'error';
  status.textContent = 'WebGPU is unavailable. Open the site over HTTPS in a WebGPU browser with hardware acceleration enabled.';
} else {
  try {
    const {default: init, start_studio} = await import('./pkg/human_host.js');
    await init();
    await start_studio();
  } catch (error) {
    console.error(error);
    document.getElementById('studio').hidden = true;
    document.getElementById('loading').hidden = false;
    document.getElementById('progress').hidden = true;
    status.className = 'error';
    status.textContent = 'Studio could not start. Check your connection and WebGPU settings, then try again.';
  }
}
