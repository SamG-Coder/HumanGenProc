"""Check the private leg inspector on the installed split studio."""
from studio_browser import browser_parser, run_browser, wait_for_design, wait_for_frame, wait_for_preset


def exercise(page, url):
    requests, errors = [], []
    page.on("pageerror", lambda e: errors.append(str(e)))
    page.on("request", lambda r: requests.append(r.url.split("/")[-1]) if "legs" in r.url else None)
    page.goto(url + "#seed=842847")
    page.check("#age")
    page.click("#continue")
    wait_for_design(page, "fat/24")
    page.click("label[for=viewLayers]")
    assert page.is_checked("#thighFit") and not requests
    page.click("#muscles")
    wait_for_preset(page, "muscles")
    page.click("#side")

    def snapshot():
        wait_for_frame(page)
        return page.locator("#viewport").screenshot()

    fitted = snapshot()
    page.uncheck("#thighFit")
    assert fitted != snapshot()
    page.check("#thighFit")
    assert not requests
    page.click("#legOverlay")
    page.wait_for_selector("#legReadout:visible")
    page.click("#legHeat")
    for enabled in (True, False):
        page.set_checked("#legFitted", enabled)
        prefix = "fit-" if enabled else ""
        for angle in range(4):
            page.select_option("#legAngle", str(angle))
            for pct in range(12, 33):
                page.select_option("#legPercent", str(pct))
                page.wait_for_selector("#legReadout:visible", timeout=10000)
                assert prefix + f"legs-{angle}-{pct}.bin" in requests
                assert page.locator("#legMaps canvas").count() == 5
    page.click("#legReset")
    page.wait_for_selector("#legReadout:visible")
    assert page.input_value("#legPercent") == "24" and page.is_checked("#legFitted")
    page.keyboard.press("Escape")
    assert page.is_hidden("#legDialog") and page.is_checked("#thighFit")
    assert page.input_value("#fatValue") == "24" and not errors, errors
    print("168 authenticated projections, local fit toggle and unchanged design passed.")


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("Run without -O to keep browser assertions enabled")
    run_browser(browser_parser(__doc__).parse_args(), exercise)
