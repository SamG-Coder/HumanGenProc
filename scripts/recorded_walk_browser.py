"""Exercise lazy walk playback, cancellation and recovery on a split studio."""
from urllib.parse import urlsplit

from lazy_browser import PROBE
from studio_browser import (
    browser_parser,
    change_fat,
    frame_difference,
    run_browser,
    verify_gate,
    verify_replay,
    wait_for_design,
    wait_for_frame,
    wait_for_preset,
)
from zero_download import body_size

WALK = "/local/bake/walk.bin"


def exercise(page, url):
    requests, errors = [], []
    page.set_default_timeout(60_000)
    page.on("request", lambda request: requests.append(request))
    page.on("pageerror", lambda error: errors.append(str(error)))
    page.route("**/*", lambda r: r.continue_() if r.request.url.startswith(url) else r.abort())

    def paths():
        return [urlsplit(r.url).path for r in requests]

    def frame():
        # Use the actual WebGPU export to exclude hovering buttons and focus rings.
        wait_for_frame(page)
        page.click("#exportToggle")
        with page.expect_download() as download:
            page.click('[data-format="png"]')
        return download.value.path().read_bytes()

    def check(clip, state, phase=None):
        page.wait_for_selector("#motionPanel:not([aria-busy])", state="attached")
        wait_for_frame(page)
        panel = page.locator("#motionPanel")
        actual = panel.get_attribute("data-clip"), panel.get_attribute("data-state")
        assert actual == (clip, state), (actual, page.text_content("#motionStatus"))
        if phase is not None:
            assert float(page.input_value("#motionScrub")) == phase
        gpu_errors = page.evaluate("lazyAudit.errors")
        assert not errors and not gpu_errors, (errors, gpu_errors)

    def changed(before, after):
        peak, channels = frame_difference(before, after)
        assert peak > 3 and channels > 1000, (peak, channels)

    def hold(action):
        previous = paths().count(WALK)
        pending = []
        page.route("**" + WALK, lambda route: pending.append(route), times=1)
        with page.expect_request("**" + WALK):
            action()
        page.wait_for_selector('#motionPanel[data-state="loading"][aria-busy=true]')
        assert page.is_visible("#motionStatus")
        assert paths().count(WALK) == previous + 1
        assert pending[0].request.headers["x-assembly-intent"] == "accepted"
        return pending[0]

    def cancelled(route):
        page.wait_for_function("path => lazyAudit.aborted.includes(path)", arg=WALK)
        route.abort()
        page.evaluate("lazyAudit.aborted.length = 0")

    def scrub(phase):
        page.locator("#motionScrub").evaluate("""(el, phase) => {
            el.value = phase;
            el.dispatchEvent(new Event("input", {bubbles:true}));
        }""", phase)

    def choose(control):
        page.click(f'label[for="{control}"]')

    page.goto(url + "#seed=838865", wait_until="networkidle")
    verify_gate(page, paths())
    requests.clear()
    page.evaluate(PROBE)
    page.check("#age")
    page.click("#continue")
    wait_for_design(page, "fat/14")
    wait_for_preset(page, "skin")
    choose("viewLayers")
    choose("viewSimulation")
    page.click("#side")
    rest = frame()
    assert WALK not in paths()

    # Pending Walk can be scrubbed, but must never render an approximation.
    pending = hold(lambda: choose("viewMotion"))
    scrub(0.34)
    verify_replay(rest, frame())
    assert paths().count(WALK) == 1
    for clip in ("Idle", "Look"):
        choose("motion" + clip)
        cancelled(pending)
        check(clip.lower(), "playing")
        pending = hold(lambda: choose("motionWalk"))
    choose("viewSimulation")
    cancelled(pending)
    check("walk", "rest", 0.)
    verify_replay(rest, frame())
    pending = hold(lambda: choose("viewMotion"))
    page.click("#motionStop")
    cancelled(pending)
    check("walk", "rest", 0.)
    print("No early walk request, fallback frame or stale clip.", flush=True)

    # Reject a bad capture, preserve the rest pose and allow an explicit retry.
    pending = hold(lambda: page.click("#motionPlay"))
    pending.fulfill(body=b"truncated")
    check("walk", "rest", 0.)
    assert page.is_visible("#motionStatus") and "retry" in page.text_content("#motionStatus")
    verify_replay(rest, frame())

    # A detail change replaces the device. Only its read may commit the latest seek.
    stale = hold(lambda: page.click("#motionPlay"))
    scrub(0.78)
    replacement = hold(lambda: page.select_option("#detail", "viewport"))
    cancelled(stale)
    wait_for_design(page, "fat/14")
    scrub(0.34)
    replacement.continue_()
    check("walk", "paused", 0.34)
    assert page.is_hidden("#motionStatus")
    assert page.evaluate("lazyAudit.devices") == 2
    print("Retry and detail replacement passed.", body_size(replacement.request), "walk bytes", flush=True)
    requests.clear()
    first = frame()
    scrub(0.78)
    changed(first, frame())
    scrub(0.34)
    verify_replay(first, frame())
    # Isolate the original skeleton at the very same pose and move it.
    # Returning at the first phase must restore the saved exterior exactly.
    choose("viewLayers")
    page.click("#skeleton")
    wait_for_preset(page, "skeleton")
    assert page.text_content("#privacyStatus") == "Skeleton"
    skeleton = frame()
    changed(first, skeleton)
    choose("viewMotion")
    scrub(0.78)
    changed(skeleton, frame())
    scrub(0.34)
    verify_replay(skeleton, frame())
    choose("viewLayers")
    # The same frozen time must retain the registered thigh on T04.
    page.click("#muscles")
    wait_for_preset(page, "muscles")
    assert page.is_checked("#thighFit")
    muscle = frame()
    changed(skeleton, muscle)
    page.uncheck("#thighFit")
    changed(muscle, frame())
    page.check("#thighFit")
    verify_replay(muscle, frame())
    choose("viewMotion")
    scrub(0.78)
    changed(muscle, frame())
    scrub(0.34)
    verify_replay(muscle, frame())
    choose("viewLayers")
    page.click("#skin")
    wait_for_preset(page, "skin")
    assert page.text_content("#privacyStatus") == "Boxer briefs"
    verify_replay(first, frame())
    choose("viewSimulation")
    change_fat(page, 32)
    edited = frame()
    choose("viewMotion")
    page.wait_for_function("() => Number(document.querySelector('#motionScrub').value) > 0")
    check("walk", "playing")
    scrub(0.34)
    check("walk", "paused", 0.34)
    current = frame()
    changed(edited, current)
    changed(first, current)
    assert WALK not in paths()
    assert page.evaluate("lazyAudit.devices") == 2

    pending = hold(lambda: page.select_option("#detail", "full"))
    requests.clear()
    with page.expect_navigation(wait_until="networkidle"):
        page.click("#lock")
    pending.abort()
    verify_gate(page, paths())
    assert not page.locator("#layers input").count() and not errors, errors
    print("Playback, reuse after composition edit and lock during download passed.", flush=True)


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("Run without -O to keep browser assertions enabled")
    run_browser(browser_parser(__doc__).parse_args(), exercise)
