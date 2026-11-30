// The islands' compatibility guard (FP-5): the one current island script never hydrates an island an older (or
// newer) renderer wrote, so a changed prop or markup leaves that page's server HTML in place instead of failing.
import { describe, expect, it, vi } from "vitest";
import { rendererTag } from "../version";
import { compatible, hydrateIslands } from "./hydrate";

const page = (stamp: string | null) => {
  document.body.innerHTML = `<article ${stamp === null ? "" : `data-renderer="${stamp}"`}>
    <div class="island" data-island="Plot" data-props="{}"><p>server HTML</p></div></article>`;
  return document.querySelector("[data-island]") as HTMLElement;
};

describe("island compatibility", () => {
  it("hydrates islands in an article of this renderer version, and on unstamped site pages", () => {
    expect(compatible(page(rendererTag()))).toBe(true);
    expect(compatible(page(null))).toBe(true);
  });

  it("leaves an island from another renderer version as its server HTML, without loading it", () => {
    const island = page("news-renderer 0.9.0");
    expect(compatible(island)).toBe(false);
    const load = vi.fn();
    hydrateIslands({ Plot: load });
    expect(load).not.toHaveBeenCalled();
    expect(island.innerHTML).toBe("<p>server HTML</p>");
  });

  it("loads an island of this version", () => {
    page(rendererTag());
    const load = vi.fn(() => new Promise<never>(() => {}));
    hydrateIslands({ Plot: load });
    expect(load).toHaveBeenCalledTimes(1);
  });
});
