import { describe, expect, it, vi } from "vitest";
import { createKeyedLoader } from "../useKeyedLoad";

const settle = () => new Promise((resolve) => setTimeout(resolve, 0));

describe("createKeyedLoader", () => {
  it("skips reloading the same key when effects are re-created", async () => {
    const run = createKeyedLoader();
    const load = vi.fn(async () => {});
    const cleanup = run("a", load);
    await settle();
    cleanup?.();
    run("a", load);
    expect(load).toHaveBeenCalledTimes(1);
  });

  it("reloads when the first load was interrupted before finishing", async () => {
    const run = createKeyedLoader();
    const load = vi.fn(async () => {});
    run("a", load)?.();
    await settle();
    run("a", load);
    expect(load).toHaveBeenCalledTimes(2);
  });

  it("marks a superseded load as stale", async () => {
    const run = createKeyedLoader();
    let finishA = () => {};
    const applied: string[] = [];
    const cleanup = run("a", async (isCurrent) => {
      await new Promise<void>((resolve) => { finishA = resolve; });
      if (isCurrent()) applied.push("a");
    });
    cleanup?.();
    run("b", async (isCurrent) => { if (isCurrent()) applied.push("b"); });
    finishA();
    await settle();
    expect(applied).toEqual(["b"]);
  });

  it("retries after a failed load", async () => {
    const run = createKeyedLoader();
    const load = vi.fn(async () => false);
    run("a", load);
    await settle();
    run("a", load);
    expect(load).toHaveBeenCalledTimes(2);
  });

  it("forgets the key after null, so reopening reloads", async () => {
    const run = createKeyedLoader();
    const load = vi.fn(async () => {});
    run("a", load);
    await settle();
    run(null, load);
    run("a", load);
    expect(load).toHaveBeenCalledTimes(2);
  });

  it("reloads a key after switching away and back", async () => {
    const run = createKeyedLoader();
    const load = vi.fn(async () => {});
    run("a", load);
    await settle();
    run("b", load)?.();
    run("a", load);
    expect(load).toHaveBeenCalledTimes(3);
  });
});
