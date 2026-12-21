"""Export protected, full-resolution study views from the live studio code."""
import math

from PIL import Image
from serve import ROOT
from studio_browser import (
    browser_parser,
    run_browser,
    wait_for_design,
    wait_for_frame,
    wait_for_preset,
)


def capture_regions(page, url):
    output = ROOT / ".local/regions"
    output.mkdir(parents=True, exist_ok=True)
    errors = []
    page.on("pageerror", lambda error: errors.append(str(error)))
    page.set_default_timeout(90000)
    page.goto(url + "#preset=17")
    page.check("#age")
    page.click("#continue")
    wait_for_design(page, "fat/17")
    wait_for_preset(page, "skin")
    page.click("label[for=viewLayers]")
    page.click("#all")
    wait_for_preset(page, "all")
    assert page.text_content("#resolution") == "457 / 457"
    assert page.text_content("#vertices") == "12,471,853"
    assert page.text_content("#triangles") == "24,886,457"
    assert page.text_content("#strands") == "204,380"

    def save(name, angle, layers="all"):
        wait_for_frame(page)
        assert page.get_attribute("#" + angle, "aria-pressed") == "true"
        assert page.get_attribute("#" + layers, "aria-pressed") == "true"
        if layers == "all":
            assert page.text_content("#visible") == "26 / 26 visible"
        assert (page.input_value("#focus"), page.text_content("#zoom")) in {
            ("head", "700%"), ("head", "583%"), ("torso", "600%")}
        page.click("#exportMenu > button")
        with page.expect_download() as download:
            page.click('[data-format="png"]')
        path = output / (name + ".png")
        download.value.save_as(path)
        with Image.open(path) as image:
            assert image.size == (1100, 1200)
            low, high = image.convert("L").getextrema()
            assert high - low > 100
        assert not errors, errors
        print(name, page.text_content("#visible"), flush=True)

    page.select_option("#focus", "head")
    page.click("#side")
    # Match the original 7x frontal reference even if the studio opens at 6x.
    page.wait_for_function("""() => ["600%", "700%"].includes(document.querySelector("#zoom").value)""")
    if page.text_content("#zoom") == "600%":
        page.dispatch_event("#viewport", "wheel", {"deltaY": -1000 * math.log(7 / 6)})
    page.wait_for_function("""() => document.querySelector("#zoom").value === "700%" """, timeout=3000)
    # One step back keeps the tip of the nose in frame for the profile.
    page.click("#minus")
    save("wide", "side")
    page.click("#skeleton")
    save("skull-wide", "side", "skeleton")
    page.click("#all")
    page.click("#front")
    page.click("#plus")
    save("clean", "front")
    page.click('label[for="viewSimulation"]')
    page.click("#expandAll")
    page.check("#beardEnable")
    assert page.text_content("#strands") == "210,363", page.text_content("#beardResult")
    print(page.text_content("#beardResult"))
    save("beard", "front")
    page.click("#side")
    page.click("#minus")
    save("beard-wide", "side")
    page.click("#front")
    page.select_option("#focus", "torso")
    for _ in range(15):
        if page.text_content("#zoom") == "600%":
            break
        page.click("#plus")
    save("chest", "front")


if __name__ == "__main__":
    run_browser(browser_parser(__doc__).parse_args(), capture_regions)
