"""Measure visible changes from a haircut and beard in the same WebGPU clip frames."""
from urllib.parse import urlsplit

from studio_browser import (browser_parser, frame_difference, run_browser, wait_for_design,
                            wait_for_frame, wait_for_preset)


def exercise(page, url):
    page.set_default_timeout(45_000)
    errors, reads = [], []
    page.on("pageerror", lambda error: errors.append(str(error)))
    page.on("request", lambda req: reads.append(urlsplit(req.url).path))
    page.goto(url + "#english-1300s=05")
    wait_for_design(page)
    wait_for_preset(page, "skin")
    page.select_option("#focus", "head")

    def frame():
        wait_for_frame(page)
        page.click("#exportToggle")
        with page.expect_download() as download:
            page.click('[data-format="png"]')
        return download.value.path().read_bytes()

    def portraits():
        result = {"rest": frame()}
        page.click('label[for="viewMotion"]')
        for clip in ("Walk", "Idle", "Look"):
            page.click(f'label[for="motion{clip}"]')
            page.locator("#motionScrub").evaluate("""el => {
                el.value = 0.35;
                el.dispatchEvent(new Event('input', {bubbles:true}));
            }""")
            page.wait_for_selector(
                f'#motionPanel[data-clip="{clip.lower()}"][data-state="paused"]', state="attached")
            result[clip] = frame()
        page.click('label[for="viewSimulation"]')
        return result

    def changed(before, after, label):
        _, reference = frame_difference(before["rest"], after["rest"])
        assert reference > 100_000, (label, "insufficient rest coverage", reference)
        for name, sample in before.items():
            peak, count = frame_difference(sample, after[name])
            print(label, name, "changed channels", count, flush=True)
            # Allow foreshortening while rejecting missing or fragmented guides.
            assert peak > 8 and reference / 2 < count < reference * 2, (label, name, peak, count)
            if name != "rest":
                motion_peak, motion_count = frame_difference(before["rest"], sample)
                assert motion_peak > 8 and motion_count > 10_000, (label, name, "stationary pose")

    assert int(page.text_content("#scalpStrands").replace(",", "")) > 50_000
    cropped = portraits()
    page.click("#groomLibrary > summary")
    page.click("#cut0")
    assert page.text_content("#scalpStrands") == "0"
    bare = portraits()
    changed(cropped, bare, "scalp")
    page.click("#beardLooks5")
    assert page.is_checked("#beardEnable")
    assert page.input_value("#beardStyle") == "3"
    changed(bare, portraits(), "beard")
    assert reads.count("/local/bake/walk.bin") == 1, "Expected the hybrid recorded walk"
    assert not errors, errors


if __name__ == "__main__":
    run_browser(browser_parser(__doc__).parse_args(), exercise)
