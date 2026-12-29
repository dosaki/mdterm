import { describe, expect, it } from "vitest";
import { ownTitle } from "./title";

describe("ownTitle", () => {
  it("drops the title a Windows console starts with: the program's path", () => {
    for (const t of [
      "C:\\windows\\System32\\WindowsPowerShell\\v1.0\\powershell.exe",
      "C:\\Windows\\system32\\cmd.exe",
      "C:\\Program Files\\PowerShell\\7\\pwsh.exe",
      "Administrator: C:\\Windows\\system32\\cmd.exe",
      "\\\\server\\share\\tools\\x.EXE",
    ]) {
      expect(ownTitle(t), t).toBe("");
    }
  });

  it("keeps a title a program set", () => {
    for (const t of ["✳ Claude Code", "vim notes.md", "Windows PowerShell", "C:\\Users\\me", "build.exe finished", "~/dev"]) {
      expect(ownTitle(t), t).toBe(t);
    }
  });
});
