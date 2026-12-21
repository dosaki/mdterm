import { describe, expect, it } from "vitest";
import { UpdateButton } from "./updateButton";

describe("UpdateButton", () => {
  it("shows the version, and hides when a later check finds none", async () => {
    let found: string | null = "1.2.3";
    const u = new UpdateButton(async () => found, async () => {});
    expect(u.button.hidden).toBe(true);
    await u.refresh();
    expect(u.button.hidden).toBe(false);
    expect(u.button.textContent).toBe("Update to v1.2.3");
    found = null;
    await u.refresh();
    expect(u.button.hidden).toBe(true);
  });

  it("offers a retry after a failed install, and retries on click", async () => {
    let calls = 0;
    const u = new UpdateButton(async () => "2.0.0", async () => {
      if (++calls === 1) throw new Error("bad download");
    });
    await u.refresh();
    await u.click();
    expect(u.button.textContent).toBe("Update failed — retry");
    expect(u.button.disabled).toBe(false);
    await u.click();
    expect(calls).toBe(2);
  });
});
